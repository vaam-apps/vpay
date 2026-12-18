//! Repository automation. Run via `cargo xtask <job>`; `cargo xtask jobs` lists them.
//!
//! `cargo xtask verify` runs the gates that `VERIFY_GATES` lists (in
//! `src/tasks/dev.rs`), because a promise nothing checks is a promise that
//! decays. **That list is the authority; this module doc is a description of
//! it, and goes stale when a gate is added.** The everyday jobs (build, test,
//! lint, the demo stack, the chart checks and the rest) live in `src/tasks/`;
//! the gates below stayed here. `check-schema` and `verify-ui` are in
//! `src/tasks/schema.rs`: the first shells out to the CrateStack CLI, a binary
//! this workspace does not build, and the second is a `git grep` gate on
//! daisyUI 4 classes daisyUI 5 removed.
//!
//! _(The count of gates was wrong more often than any other number here: it
//! said "twelve" until 2026-09-18, when it was two behind and the bullet list
//! below was three behind. `verify-doc-counts` now measures the list.)_
//!
//! The xtask commands among them:
//!
//! * `verify-no-mocks`  — no test double is reachable from a shipping binary.
//! * `verify-status`    — every `NotImplemented` is declared in `docs/status.md`.
//! * `verify-errors`    — every error type classifies itself, and `anyhow`
//!   stays at the process edge (`docs/adr/0011-error-modelling.md`).
//! * `verify-sdk-parity` — every ✅ in `docs/sdks/parity.md` names a test that
//!   exists, every ⛔ carries a date, and the matrix agrees with the SDKs in
//!   **both** directions: every `<resource>.<method>` either SDK declares has
//!   a row, and every such row names a method at least one SDK declares
//!   unless every cell dates it as a gap (`docs/adr/0015-sdk-parity.md`).
//!   The code→doc half landed 2026-09-06; before it, deleting a whole
//!   capability row was measured to pass.
//! * `verify-links`     — every relative link in a tracked `*.md` resolves to
//!   a tracked path. New 2026-09-05; before it, `cargo xtask docs-check` printed
//!   "link checking is not implemented yet" and exited 0.
//! * `verify-npm-scope` — every publishable npm package under `sdks/` is
//!   named `@vaam-apps/vpay-*`, says `publishConfig.access: "public"`, and
//!   ships a `files` allowlist with a `dist/` entry point; every private one
//!   declares no `publishConfig`; and no retired `@vpay/*` package name
//!   survives outside `docs/plans`, `docs/adr`, `docs/status.md` and
//!   `docs/status/`. New
//!   2026-09-05: before it, deleting the one line that makes a scoped
//!   `npm publish` possible was caught by nothing in the repository.
//! * `verify-icons`  — Feather is the only icon set. No Material icon in the
//!   Kotlin, no SF Symbol in the Swift, no other icon package and no inline
//!   icon `<svg>` in the web code. Not in `verify` or `verify-all`: it is a
//!   separate step, so the count of `verify` gates is unmoved.
//! * `verify-serde`  — every serialisable type under `backends/crates/*/src`
//!   carries `#[serde(rename_all = "snake_case")]`, renames every
//!   field/variant itself, or is exempted with a reason in ADR-0016's table.
//!   Two-directional: an exemption for a type that now complies fails too.
//!   New 2026-09-05 (ADR-0016, standard 3).
//! * `verify-repositories` — nothing outside `vpay-db` names a concrete
//!   repository implementation. New 2026-09-05 (ADR-0016, standard 5); the
//!   set of concrete types is derived from `vpay-db`'s own source rather than
//!   listed, so a store nobody has written yet is covered.
//! * `verify-toolchain` — `backends/Dockerfile`'s `FROM rust:<version>` names
//!   the compiler `rust-toolchain.toml` pins. New 2026-09-05, in the review of
//!   the 1.95.0 -> 1.98.0 bump: before it, a `FROM` line left a compiler
//!   behind passed the whole of `cargo xtask ci`, because nothing here compiles the
//!   Dockerfile.
//!
//! * `verify-migrations` — every migration file's SHA-256 matches its entry in
//!   `backends/migrations/MANIFEST.sha256`; an applied migration is immutable.
//!   New 2026-09-07 (issue #76), after PR #39 reflowed a comment in `0028` and
//!   bricked every database that had applied the original bytes. It had no
//!   bullet here until 2026-09-18.
//!
//! * `verify-versions` — every version release-please owns agrees, and every
//!   line it must rewrite still carries its `x-release-please-version`
//!   comment. New 2026-09-17 (PR #201); it had no bullet here until
//!   2026-09-18.
//!
//! * `verify-privacy-inventory` — every database column the migrations create
//!   is classified in `schemas/privacy-inventory.yaml`, and every classification
//!   names a live column (two-directional), plus the element-field and
//!   non-database-surface validation. New 2026-09-16 (issue #144): before it,
//!   a privacy-relevant column could be added to a migration with no record
//!   of the data it holds, and nothing failed.
//!
//! * `verify-doc-counts` — every number a document marks as countable still
//!   equals what this tree counts, including the gate tally in the sentence
//!   above. New 2026-09-20, out of a survey that found 35 checkably-false
//!   claims in the live docs, thirteen of them numbers that had drifted, and
//!   not one of them in a claim any gate reads. It is the only gate here that
//!   changed a number it is itself responsible for checking: adding it is what
//!   made the recipe's tally fifteen.
//! * `verify-mcp-parity` — every `/v1` route has a row in
//!   `docs/api/mcp-parity.md` naming the MCP tool that serves it or a dated
//!   gap, and every `@mcp(tool: …)` in `schemas/vpay.cstack` is named by one
//!   (ADR-0033 D8, 2026-10-26). The sixteenth.
//!
//! * `verify-security-inventory` — every security asset, trust tier, live
//!   table, secret class, control evidence path and tracked gap in
//!   `schemas/security-inventory.yaml` still matches the tree. The table set is
//!   checked in both directions, `deny_unknown_fields` refuses a misspelt key,
//!   config keys are a closed set, cited test names must exist, and a gap
//!   issue number must be cited by a document under `docs/`. New 2026-10-26
//!   (issue #150, ADR-0034).
//!
//! A **nineteenth** gate needs the network, so it is opt-in
//! (`cargo xtask docs-check-citations`) and is **not** part of `cargo xtask ci`.
//! Nineteenth and not eleventh: eighteen gates, then the advisory
//! `verify-docs` report, then this. _(It said "eleventh" — true when the
//! recipe listed ten — until 2026-09-18, "sixteenth" until 2026-09-20 and
//! "seventeenth" until 2026-10-26, and "eighteenth" until 2026-11-16. The
//! the xtask jobs' own header block already counted it this way.)_:
//!
//! * `verify-citations` — every workflow-run id, pull request and issue a
//!   document cites as evidence exists. It fails rather than skips when `gh`
//!   is missing or unauthenticated: a check that downgrades itself reports
//!   success for a run in which nothing was checked.
//!
//! One reports rather than enforcing:
//!
//! * `verify-docs`      — doc-comment volume, long functions, ```` ```ignore ````
//!   fences and `#[allow]`s. It **never fails a build**: Step 7's decision (4)
//!   is that a comment budget is a report, because the cheapest way to pass a
//!   ratio gate is to delete the `# Errors` sections ADR-0011 depends on.
//!
//! One does real work rather than checking:
//!
//! * `gen-signing-key`  — generates the RS256 key the OP signs with, offline,
//!   for an operator to load into a Kubernetes Secret.
//! * `gen-envelope-key` — generates an Ed25519 seed for the signed `/v1`
//!   transport (a merchant's signing key, or one of the server's two response
//!   keys) and writes its public half beside it.
//!
//! # Dependencies
//!
//! The `verify-*` commands other than `verify-no-mocks` take no crate
//! dependencies at all and match on text rather than on types — see
//! [`has_classify_impl`] for what that costs. That is still true of them, and
//! of the two added on 2026-09-05, which reach for a *subprocess* rather than
//! a crate: `verify-links` asks `git ls-files` what the repository actually
//! tracks, because a directory walk would let an untracked scratch file
//! satisfy a link, and `verify-citations` asks `gh` — the one command here
//! allowed to need the network, and the reason it is not in `cargo xtask ci`.
//!
//! `gen-signing-key` is what put four crates
//! (`rsa`, `rand`, `sha2`, `base64`) in this crate's manifest: generating an
//! RSA key and computing an RFC 7638 thumbprint cannot be done by string
//! matching. They are all already in the workspace lockfile, so nothing new
//! is *fetched*; the verify gates simply compile a little more before they
//! run. What was deliberately *not* done is taking a dependency on
//! `vpay-api` to share its thumbprint code — that would drag axum, sqlx and
//! the whole authkestra stack into every CI convention check. See
//! [`rfc7638_thumbprint`] for how the resulting duplication is kept honest.

// This is a CLI; stdout is its output medium, not stray debugging.
#![allow(clippy::print_stdout)]

mod generated;
mod tasks;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().cloned().unwrap_or_else(|| "help".into());
    let root = repo_root();

    if let Some(result) = tasks::dispatch(&cmd, &args, &root) {
        return finish(result);
    }

    let result = match cmd.as_str() {
        "verify-no-mocks" => verify_no_mocks(&root),
        "verify-status" => verify_status(&root),
        "verify-errors" => verify_errors(&root),
        "verify-sdk-parity" => verify_sdk_parity(&root),
        "verify-links" => verify_links(&root),
        "verify-npm-scope" => verify_npm_scope(&root),
        "verify-serde" => verify_serde(&root),
        "verify-repositories" => verify_repositories(&root),
        "verify-toolchain" => verify_toolchain(&root),
        "verify-migrations" => verify_migrations(&root),
        "verify-versions" => verify_versions(&root),
        "verify-privacy-inventory" => verify_privacy_inventory(&root),
        "verify-security-inventory" => verify_security_inventory(&root),
        "verify-doc-counts" => verify_doc_counts(&root),
        "verify-mcp-parity" => verify_mcp_parity(&root),
        "verify-citations" => verify_citations(&root),
        "verify-icons" => verify_icons(&root),
        "verify-generated" => generated::verify_generated(&root),
        "gen-dash-client" => generated::gen_dash_client(&root),
        "gen-pigeon" => generated::gen_pigeon(&root),
        "flutter-version" => generated::flutter_version(&root).map(|v| println!("{v}")),
        // `verify-citations` is deliberately absent from `verify-all`: it
        // needs the network, and `verify-all` is what an offline gate list
        // runs.
        "verify-all" => verify_no_mocks(&root)
            .and_then(|()| verify_status(&root))
            .and_then(|()| verify_errors(&root))
            .and_then(|()| verify_sdk_parity(&root))
            .and_then(|()| verify_links(&root))
            .and_then(|()| verify_npm_scope(&root))
            .and_then(|()| verify_serde(&root))
            .and_then(|()| verify_repositories(&root))
            .and_then(|()| verify_toolchain(&root))
            .and_then(|()| verify_migrations(&root))
            .and_then(|()| verify_versions(&root))
            .and_then(|()| verify_privacy_inventory(&root))
            .and_then(|()| verify_security_inventory(&root))
            .and_then(|()| verify_doc_counts(&root))
            .and_then(|()| verify_mcp_parity(&root)),
        // Not `Result`-shaped like the gates above, and that is the
        // point: there is nothing here for a caller to fail on. See
        // `verify_docs`.
        "verify-docs" => {
            verify_docs(&root);
            Ok(())
        }
        "gen-signing-key" => gen_signing_key(&args),
        "gen-envelope-key" => gen_envelope_key(&args),
        "help" | "--help" | "-h" => {
            println!(
                "usage: cargo xtask \
                 <verify-no-mocks|verify-status|verify-errors|verify-sdk-parity|verify-links\
                 |verify-npm-scope|verify-serde|verify-repositories\
                 |verify-toolchain|verify-migrations|verify-versions\
                 |verify-privacy-inventory|verify-security-inventory|verify-doc-counts|verify-mcp-parity|verify-all>\n\
                 \x20      cargo xtask verify-icons       (a gate; Feather is the only icon set)\n\
                 \x20      cargo xtask verify-generated   (a gate; no generated file is tracked)\n\
                 \x20      cargo xtask gen-dash-client    (writes the dashboard's API client; needs `cratestack`)\n\
                 \x20      cargo xtask gen-pigeon         (writes the Flutter plugin's channel code; needs `dart`)\n\
                 \x20      cargo xtask flutter-version    (prints the pin of flutter-toolchain.toml)\n\
                 \x20      cargo xtask verify-citations   (a gate; needs `gh` and the network)\n\
                 \x20      cargo xtask verify-docs        (a report; never fails)\n\
                 \x20      cargo xtask gen-signing-key --out <dir>\n\
                 \x20      cargo xtask gen-envelope-key --out <dir> --name <stem> [--world-readable]\n{}",
                tasks::HELP
            );
            Ok(())
        }
        other => Err(format!("unknown command: {other}")),
    };

    finish(result)
}

fn finish(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("xtask: {msg}");
            ExitCode::FAILURE
        }
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap_or(Path::new("."))
        .to_path_buf()
}

/// Crates that may only ever appear under `[dev-dependencies]`.
const TEST_ONLY: [&str; 6] = [
    "vpay-testkit",
    "wiremock",
    "testcontainers",
    "testcontainers-modules",
    "mockall",
    "fake",
];

/// Manifests that produce a shipping binary.
///
/// One since 2026-09-07 (issue #77): `vpay-worker-bin` was folded into
/// `vpay-server` as the `worker` subcommand, so there is one manifest, one
/// binary and one image. The arrays stay arrays rather than becoming scalars
/// because what this gate is *about* is "every shipping binary", and a second
/// one is a plausible future — an operator CLI that ships in the same image
/// would be one.
const SHIPPING: [&str; 1] = ["backends/apps/vpay-server/Cargo.toml"];

/// The same, by package name, for the `cargo metadata` walk.
const SHIPPING_PACKAGES: [&str; 1] = ["vpay-server"];

/// Fail if a test double is reachable from a shipping binary's runtime deps.
///
/// A stub rail is a WireMock *host in configuration*, never a linked
/// implementation. See `docs/adr/0006-no-mocks-in-main-processes.md`.
fn verify_no_mocks(root: &Path) -> Result<(), String> {
    let mut problems = Vec::new();

    for rel in SHIPPING {
        let path = root.join(rel);
        let text = fs::read_to_string(&path).map_err(|e| format!("{rel}: {e}"))?;
        let runtime = runtime_dependency_section(&text);
        for banned in TEST_ONLY {
            if runtime.lines().any(|l| l.trim_start().starts_with(banned)) {
                problems.push(format!("{rel} has a runtime dependency on `{banned}`"));
            }
        }
    }

    // Nothing outside the testkit itself may reference a stub adapter type,
    // and no shipping binary may open a pool that pretends to be connected.
    for src in rust_sources(&root.join("backends/apps")) {
        let text = fs::read_to_string(&src).unwrap_or_default();
        for violation in app_source_violations(&text) {
            problems.push(format!("{} {violation}", src.display()));
        }
    }

    // The whole graph, not just the two app manifests — see
    // `test_only_reachable_from` and `test_only_declared_by_a_workspace_member`
    // for what the manifest scan above could not see, and why the two rules
    // catch different halves of the same defect.
    let metadata = cargo_metadata(root)?;
    problems.extend(test_only_reachable_from(&metadata, &SHIPPING_PACKAGES));
    problems.extend(test_only_declared_by_a_workspace_member(&metadata));

    if problems.is_empty() {
        println!("verify-no-mocks: ok — no test double reachable from a shipping binary");
        Ok(())
    } else {
        Err(format!(
            "no-mocks violations:\n  - {}",
            problems.join("\n  - ")
        ))
    }
}

/// Type names a shipping binary must not so much as spell.
///
/// Matched against the raw file, comments included: a binary that names a
/// stub adapter in a comment is describing a code path someone intended, and
/// the point of ADR-0006 is that there is nothing to describe.
const STUB_ADAPTER_NAMES: [&str; 4] = ["MockAdapter", "FakeAdapter", "StubAdapter", "DummyAdapter"];

/// What is wrong with one source file under `backends/apps`, phrased to
/// follow the file's path in a violation line.
///
/// Split out of [`verify_no_mocks`] so it can be driven over a synthetic
/// file: the check reads the two shipping binaries, so the only way to see
/// it fire without breaking them is to hand it text.
///
/// The `connect_lazy` half is the one that needs explaining.
/// `vpay_db::connect_lazy` is not a test double — the pool is the real
/// `sqlx` one and every query really reaches Postgres — which is exactly why
/// no linter and no `[dev-dependencies]` rule would ever object to it. What
/// it *does* is defeat the property `vpay_db::connect` exists to hold: a
/// process that cannot reach its database must fail at boot rather than at
/// the first payment. A binary that opened its pool lazily would report
/// itself started, pass its own readiness probe, and discover Postgres was
/// gone at the moment a merchant's confirm arrived. `connect_lazy` is public
/// solely so `vpay-api`'s unit tests can prove what an unreachable database
/// answers; this is the guard that keeps it there.
///
/// Comments and `#[cfg(test)]` items are stripped for that half (a binary's
/// own tests may legitimately want a pool that never connects, and a comment
/// naming the function is documentation) but deliberately *not* for
/// [`STUB_ADAPTER_NAMES`].
fn app_source_violations(text: &str) -> Vec<String> {
    let mut out: Vec<String> = STUB_ADAPTER_NAMES
        .iter()
        .filter(|needle| text.contains(**needle))
        .map(|needle| format!("mentions `{needle}`"))
        .collect();

    if searchable(text).contains("connect_lazy") {
        out.push(
            "calls `vpay_db::connect_lazy` outside `#[cfg(test)]`; a shipping binary opens \
             its pool with `vpay_db::connect`, which fails at boot when the database is \
             unreachable rather than at the first payment (ADR-0006)"
                .to_owned(),
        );
    }

    out
}

/// Runs `cargo metadata` and returns the parsed document.
///
/// The two `verify-*` checks that came before this one match on text and take
/// no dependencies, on purpose (see the module docs). This one cannot: "is a
/// test double reachable from a shipping binary" is a question about the
/// resolved dependency *graph*, including which edges are `dev` and which are
/// not, and a manifest grep cannot answer it — that is exactly the hole this
/// function exists to close. `serde_json` is already in the workspace
/// lockfile, so nothing new is fetched.
///
/// No `--all-features`: enabling optional dependencies would report edges the
/// shipping build does not have, and a check that cries wolf gets disabled.
/// No `--offline` either — a fresh clone with no registry cache should fail
/// loudly here rather than silently pass a supply-chain gate.
fn cargo_metadata(root: &Path) -> Result<serde_json::Value, String> {
    let output = std::process::Command::new(std::env::var("CARGO").unwrap_or("cargo".into()))
        .args(["metadata", "--format-version", "1"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("running `cargo metadata`: {e}"))?;

    if !output.status.success() {
        return Err(format!(
            "`cargo metadata` failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    serde_json::from_slice(&output.stdout).map_err(|e| format!("parsing `cargo metadata`: {e}"))
}

/// Every [`TEST_ONLY`] crate reachable from `roots` through a non-dev edge.
///
/// # The hole this revealed, and the one it closes
///
/// [`verify_no_mocks`]'s original check read the two app manifests and
/// nothing else, so a test double one hop away was invisible: `vpay-testkit`
/// declared the Rust `wiremock` crate under `[dependencies]` — a *runtime*
/// dependency of a crate whose entire reason to exist is being test-only —
/// and the gate that exists to prevent exactly that was green for months.
/// Nothing in the manifests of `vpay-server` (nor of `vpay-worker-bin`, which
/// was a second shipping binary until issue #77) mentioned
/// wiremock, and nothing ever would; the defect was in the middle of the
/// graph. ADR-0006's rule is about *reachability*, so a check has to be
/// too — but note that this walk does **not** catch that historical case:
/// `vpay-testkit` is a dev-dependency everywhere, so it is unreachable from
/// either binary, and a graph walk alone would have called it clean. That
/// case is caught by [`test_only_declared_by_a_workspace_member`], which
/// refuses a test-only crate under any workspace member's `[dependencies]`.
/// What *this* walk closes is the other half: a crate on a non-dev path from
/// a binary that itself pulls a test double, which the manifest scan could
/// never see.
///
/// # What counts as an edge
///
/// Only `dep_kinds` entries whose `kind` is null — a normal dependency.
/// `dev` is excluded because a dev-dependency is not linked into the binary
/// (that is the whole permission ADR-0006 grants), and `build` is excluded
/// because a build script's dependency runs at compile time and ships in
/// nothing — the same line the manifest scan already drew by ignoring
/// `[build-dependencies]`.
///
/// Takes the parsed document rather than running cargo itself, so the walk
/// can be proven against a synthetic graph — including graphs this workspace
/// does not have and must never grow.
fn test_only_reachable_from(metadata: &serde_json::Value, roots: &[&str]) -> Vec<String> {
    let Some(nodes) = metadata
        .get("resolve")
        .and_then(|resolve| resolve.get("nodes"))
        .and_then(serde_json::Value::as_array)
    else {
        // A document with no resolve graph is not "no violations": it is a
        // check that did not run, and this one must never pass by finding
        // nothing.
        return vec!["`cargo metadata` returned no resolve graph to walk".to_owned()];
    };

    // id -> (name, non-dev dependency ids)
    let mut graph: BTreeMap<&str, (&str, Vec<&str>)> = BTreeMap::new();
    for node in nodes {
        let Some(id) = node.get("id").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let deps = node
            .get("deps")
            .and_then(serde_json::Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let linked = deps
            .iter()
            .filter(|dep| {
                dep.get("dep_kinds")
                    .and_then(serde_json::Value::as_array)
                    .is_some_and(|kinds| {
                        kinds
                            .iter()
                            .any(|kind| kind.get("kind").is_none_or(serde_json::Value::is_null))
                    })
            })
            .filter_map(|dep| dep.get("pkg").and_then(serde_json::Value::as_str))
            .collect();
        graph.insert(id, (package_name_of(metadata, id).unwrap_or(id), linked));
    }

    let mut problems = Vec::new();
    for root_name in roots {
        let Some(root_id) = graph
            .iter()
            .find(|(_, (name, _))| name == root_name)
            .map(|(id, _)| *id)
        else {
            // A renamed or removed binary must fail the check, not silently
            // shrink it — the same instinct `verify_errors` applies to an
            // empty crate directory.
            problems.push(format!(
                "`{root_name}` is not in the resolve graph; verify-no-mocks cannot check it"
            ));
            continue;
        };

        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut queue = vec![root_id];
        while let Some(id) = queue.pop() {
            if !seen.insert(id) {
                continue;
            }
            let Some((name, deps)) = graph.get(id) else {
                continue;
            };
            if id != root_id && TEST_ONLY.contains(name) {
                problems.push(format!(
                    "`{name}` is reachable from `{root_name}` through non-dev dependencies"
                ));
            }
            queue.extend(deps.iter().copied());
        }
    }

    problems.sort_unstable();
    problems.dedup();
    problems
}

/// Pairs of (workspace member, [`TEST_ONLY`] crate) that may legitimately be a
/// runtime dependency.
///
/// `vpay-testkit` *wraps* testcontainers — starting a real
/// `postgres:16-alpine` or `wiremock/wiremock` container is the thing it
/// exists to do, and a container is not a test double (ADR-0006 says a stub
/// rail **is** a WireMock host reached over HTTP). So these two edges are the
/// intent, not a violation.
///
/// `wiremock` — the Rust crate, an *in-process* HTTP double — is deliberately
/// absent, for any member. Its only legitimate use is as a dev-dependency of
/// a test target that stubs something over loopback inside its own process;
/// as a runtime dependency of a library it is the beginning of an in-process
/// rail stub, which is the one thing ADR-0006 forbids outright.
const TEST_ONLY_RUNTIME_ALLOWED: [(&str, &str); 2] = [
    ("vpay-testkit", "testcontainers"),
    ("vpay-testkit", "testcontainers-modules"),
];

/// Every workspace member that lists a [`TEST_ONLY`] crate as a *runtime*
/// dependency, allowlist aside.
///
/// # Why this exists next to the reachability walk
///
/// They catch different halves. [`test_only_reachable_from`] answers
/// ADR-0006's literal question — is a double linked into a shipping binary —
/// and by construction it says nothing about a crate the binaries reach only
/// through dev edges. That is exactly where the real defect sat: `wiremock`
/// was a runtime dependency of `vpay-testkit`, and `vpay-testkit` is a
/// dev-dependency everywhere, so the graph walk alone would have called it
/// clean (verified, not assumed: re-adding that single line leaves the walk
/// green, and adding one non-dev edge onto the testkit makes it red).
///
/// It was still a defect worth failing on. AGENTS.md's rule is the stronger
/// one — these crates "may appear **only** under `[dev-dependencies]`" — and
/// a test-only crate carrying an in-process double as a runtime dependency is
/// a loaded gun in the middle of the graph: the day anything takes a non-dev
/// edge to it, the double ships.
fn test_only_declared_by_a_workspace_member(metadata: &serde_json::Value) -> Vec<String> {
    let members: BTreeSet<&str> = metadata
        .get("workspace_members")
        .and_then(serde_json::Value::as_array)
        .map(|ids| {
            ids.iter()
                .filter_map(serde_json::Value::as_str)
                .collect::<BTreeSet<&str>>()
        })
        .unwrap_or_default();

    let Some(packages) = metadata
        .get("packages")
        .and_then(serde_json::Value::as_array)
    else {
        return vec!["`cargo metadata` returned no packages to check".to_owned()];
    };

    let mut problems = Vec::new();
    for package in packages {
        let Some(id) = package.get("id").and_then(serde_json::Value::as_str) else {
            continue;
        };
        if !members.contains(id) {
            continue;
        }
        let Some(name) = package.get("name").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let dependencies = package
            .get("dependencies")
            .and_then(serde_json::Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();

        for dependency in dependencies {
            // `kind` is absent or null for a normal dependency; "dev" and
            // "build" are the two that never ship.
            let is_runtime = dependency
                .get("kind")
                .is_none_or(serde_json::Value::is_null);
            let Some(dep_name) = dependency.get("name").and_then(serde_json::Value::as_str) else {
                continue;
            };
            if is_runtime
                && TEST_ONLY.contains(&dep_name)
                && !TEST_ONLY_RUNTIME_ALLOWED.contains(&(name, dep_name))
            {
                problems.push(format!(
                    "workspace member `{name}` lists test-only crate `{dep_name}` under \
                     [dependencies]; it belongs under [dev-dependencies]"
                ));
            }
        }
    }

    problems.sort_unstable();
    problems.dedup();
    problems
}

/// The `name` of the package with this id, from `metadata.packages`.
///
/// Package ids are opaque (their spelling changed in Cargo 1.77 and may again),
/// so the name is looked up rather than parsed out of the id.
fn package_name_of<'a>(metadata: &'a serde_json::Value, id: &str) -> Option<&'a str> {
    metadata
        .get("packages")?
        .as_array()?
        .iter()
        .find(|package| package.get("id").and_then(serde_json::Value::as_str) == Some(id))?
        .get("name")?
        .as_str()
}

/// Everything before the first `[dev-dependencies]` / `[build-dependencies]`.
fn runtime_dependency_section(manifest: &str) -> String {
    let mut out = String::new();
    let mut in_dev = false;
    for line in manifest.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_dev = t.contains("dev-dependencies") || t.contains("build-dependencies");
        }
        if !in_dev {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The heading in `docs/status.md` whose bullet list is the declaration this
/// check compares the code against.
///
/// A named section rather than "anywhere in the file", because the check now
/// runs in both directions and the two directions must read the *same* list.
/// Matching a token anywhere in the prose would let a token that is only
/// mentioned in a sentence satisfy the code→docs direction while the
/// docs→code direction (which has to enumerate) never sees it — two rules
/// disagreeing about what "declared" means is how a status page starts
/// lying.
const STATUS_TOKEN_HEADING: &str = "### Unimplemented items tracked by `verify-status`";

/// The data file [`verify_status`] reads. It was `docs/status.md` until the
/// docs moved to the maintainers' private records on 2026-12-03; the list moved
/// here unchanged, under the same heading.
const STATUS_DATA: &str = "schemas/not-implemented.md";

/// Fail if the code claims something is unbuilt that `docs/status.md` does not
/// declare — or vice versa. Keeps the status page honest by construction.
///
/// # Both directions, and why the second one is the one that rots
///
/// `AGENTS.md` promises this check "fails in both directions". Only the first
/// half was implemented: a `NotImplemented("…")` token with no bullet failed
/// the build, but a bullet naming a token no code carries passed silently.
/// That is the direction that actually rots, because it is what happens
/// *every time something gets built*: the implementer deletes the token,
/// forgets the bullet, and the status page goes on advertising an
/// unimplemented item that has shipped. A status page that under-claims is
/// still a lie, and it is the lie that makes people stop reading it.
///
/// # Only shipping code counts
///
/// The scan skips `tests/` directories and `#[cfg(test)]` items, exactly as
/// `verify-errors` does and for the same reason: a token inside a test is a
/// *fixture* — `vpay-worker`'s error tests build a
/// `ProviderError::NotImplemented("mtn_momo::submit")` to assert how it
/// classifies — and it names nothing a merchant can reach. Counting fixtures
/// would force `docs/status.md` to declare items that are implemented, which
/// is precisely the false claim the docs→code direction exists to catch.
fn verify_status(root: &Path) -> Result<(), String> {
    let status_path = root.join(STATUS_DATA);
    let status = fs::read_to_string(&status_path).map_err(|e| {
        format!("{STATUS_DATA}: {e} (the list of unimplemented items is mandatory)")
    })?;
    let declared = declared_tokens(&status)?;

    let backends = root.join("backends");
    let rails = adapter_rail_codes(&backends);

    let mut found = BTreeSet::new();
    let mut carried_by: BTreeMap<String, BTreeSet<PathBuf>> = BTreeMap::new();
    for src in rust_sources(&backends) {
        // A token in an integration test is a fixture, not a shipping claim.
        if src.components().any(|c| c.as_os_str() == "tests") {
            continue;
        }
        let text = fs::read_to_string(&src).unwrap_or_default();
        // Scan the whole file, not line by line: rustfmt wraps long calls, and
        // a line-based scan silently under-reports. That would make this check
        // pass while an unimplemented path went undeclared — the exact failure
        // it exists to prevent. `searchable` drops comments and `#[cfg(test)]`
        // items first, so neither a doc comment quoting a token nor a unit
        // test constructing one counts as shipping code.
        for token in scan_not_implemented(&searchable(&text)) {
            carried_by
                .entry(token.clone())
                .or_default()
                .insert(src.clone());
            found.insert(token);
        }
    }

    let mut problems = Vec::new();
    let undeclared: Vec<&str> = found
        .iter()
        .filter(|token| !declared.contains(*token))
        .map(String::as_str)
        .collect();
    if !undeclared.is_empty() {
        problems.push(format!(
            "these unimplemented items are missing from {STATUS_DATA} under\n  \
             `{STATUS_TOKEN_HEADING}`:\n  - {}",
            undeclared.join("\n  - ")
        ));
    }
    let unbuilt: Vec<&str> = declared
        .iter()
        .filter(|token| !found.contains(*token))
        .map(String::as_str)
        .collect();
    if !unbuilt.is_empty() {
        problems.push(format!(
            "{STATUS_DATA} declares these unimplemented items and no shipping code carries \
             them\n  (they were built, or renamed, and the status page still advertises them \
             as gaps):\n  - {}",
            unbuilt.join("\n  - ")
        ));
    }
    let strays = foreign_rail_tokens(root, &rails, &carried_by);
    if !strays.is_empty() {
        problems.push(format!(
            "these unimplemented items name one rail and are carried by another crate\n  \
             (a copy-paste between adapters, which the two directions above cannot see \
             because\n  they compare token *strings* and neither knows where a token \
             lives):\n  - {}",
            strays.join("\n  - ")
        ));
    }

    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }

    println!(
        "verify-status: ok — {} unimplemented item(s), all declared in {STATUS_DATA} and all \
         still in shipping code",
        found.len()
    );
    Ok(())
}

/// Every rail code this workspace ships an adapter for, mapped to the crate
/// directory that owns it.
///
/// Derived from the directory name — `vpay-adapter-orange-money` →
/// `orange_money` — because `xtask` cannot call `ProviderAdapter::code()`: it
/// is a text tool that must not link the workspace it checks. The two have
/// never disagreed, and `adapter_codes_are_unique` in the conformance suite is
/// what would notice if a rail's `code()` stopped matching its crate.
///
/// Returns an empty map when there is no `crates/` directory, which is what
/// the unit tests' temporary trees look like; [`foreign_rail_tokens`] then
/// constrains nothing, exactly as it should on a tree with no adapters.
fn adapter_rail_codes(backends: &Path) -> BTreeMap<String, PathBuf> {
    const ADAPTER_PREFIX: &str = "vpay-adapter-";

    let mut out = BTreeMap::new();
    let Ok(entries) = fs::read_dir(backends.join("crates")) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(rail) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_prefix(ADAPTER_PREFIX))
        else {
            continue;
        };
        out.insert(rail.replace('-', "_"), path);
    }
    out
}

/// Tokens whose prefix names a rail that does not own the file they are
/// written in.
///
/// # The hole this closes, measured
///
/// `verify_status`'s two directions compare *sets of strings*. Neither knows
/// which file a token came from, so an adapter answering another rail's token
/// is invisible to both as long as the pair of sets still matches. Measured
/// on 2026-09-15, on the tree that flipped `orange_money` to
/// `supports_refunds: true`: with `NotImplemented("orange_money::refund")` in
/// the Orange adapter replaced by `NotImplemented("mtn_momo::refund")` — a
/// plausible copy-paste, since the adapters' `refund` bodies are one line
/// apart — the gate first failed with *"docs/status.md declares
/// `orange_money::refund` and no shipping code carries it"*. That message
/// invites exactly the wrong repair: delete the bullet. With the bullet then
/// deleted, `cargo xtask verify-status` printed **"ok — 1 unimplemented
/// item(s)"**, with a whole rail's gap gone from the status page and an
/// adapter blaming MTN for it.
///
/// `a_rail_without_the_refund_capability_answers_unsupported` in the
/// conformance suite also catches that mutation, and was written for it. It is
/// not a substitute: it covers `refund` on the two configured rails, it needs
/// Docker, and it is not what `AGENTS.md` points at when it says every token
/// must appear in `docs/status.md`. This check covers every token on every
/// rail and runs in `cargo xtask verify`.
///
/// # What it deliberately does not constrain
///
/// Only prefixes that *are* a shipping rail code are checked. A token named
/// `worker::poll` or `ledger::post` is unconstrained, because this repository
/// has no convention saying where such a token may live and inventing one in a
/// gate would be a rule about characters rather than about a rail. The
/// spelling it does rely on — `<rail>::<fn>`, `AGENTS.md` § 2 — is the one
/// both tokens in the tree already use.
fn foreign_rail_tokens(
    root: &Path,
    rails: &BTreeMap<String, PathBuf>,
    carried_by: &BTreeMap<String, BTreeSet<PathBuf>>,
) -> Vec<String> {
    let show = |p: &Path| p.strip_prefix(root).unwrap_or(p).display().to_string();

    let mut out = Vec::new();
    for (token, sources) in carried_by {
        let Some((rail, _)) = token.split_once("::") else {
            continue;
        };
        let Some(owner) = rails.get(rail) else {
            continue;
        };
        for src in sources {
            if !src.starts_with(owner) {
                out.push(format!(
                    "`{token}` is carried by {} — a `{rail}::…` token belongs to {}",
                    show(src),
                    show(owner)
                ));
            }
        }
    }
    out
}

/// The tokens listed under [`STATUS_TOKEN_HEADING`], one per `- \`token\`` bullet.
///
/// Stops at the next heading of any level, so an item added to a *later*
/// section is not silently adopted into this list.
///
/// A missing heading is a hard error rather than an empty list: an empty
/// list would make the docs→code direction vacuous and the code→docs
/// direction fail on every token at once, and the real cause — someone
/// renamed the section — would appear nowhere in the message.
fn declared_tokens(status: &str) -> Result<BTreeSet<String>, String> {
    let after = status
        .split_once(STATUS_TOKEN_HEADING)
        .map(|(_, rest)| rest);
    let Some(after) = after else {
        return Err(format!(
            "{STATUS_DATA} has no `{STATUS_TOKEN_HEADING}` section; it is where every \
             ProviderError::NotImplemented token is declared (AGENTS.md rule 2)"
        ));
    };

    let mut out = BTreeSet::new();
    for line in after.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            break;
        }
        let Some(bullet) = line.strip_prefix("- ") else {
            continue;
        };
        let Some(quoted) = bullet.trim().strip_prefix('`') else {
            continue;
        };
        if let Some((token, _)) = quoted.split_once('`') {
            out.insert(token.to_owned());
        }
    }
    Ok(out)
}

/// The call this gate counts. Written once so the scanner and its tests
/// cannot drift apart on the spelling.
const NOT_IMPLEMENTED_CALL: &str = "NotImplemented(";

/// Extract every `NotImplemented("token")` argument that shipping *code*
/// makes — never one a comment, a doc attribute or a string literal merely
/// spells out.
///
/// Whitespace-tolerant, because rustfmt may put the string literal on its own
/// line. Ignores the enum declaration itself, which has no string literal.
///
/// # Why this lexes instead of matching text
///
/// This used to be `text.match_indices("NotImplemented(")` over a caller that
/// had stripped comments line-first. Two shapes got through, both of them
/// prose: a *trailing* `// … NotImplemented("x") …` comment (the stripper
/// only dropped lines that *began* with `//`) and any raw string literal
/// carrying the token. Either one forced a phantom bullet into
/// `docs/status.md` — and because the check runs in both directions, that
/// bullet then had to stay, so the docs→code half could be satisfied by
/// nothing but prose. The louder cost is the one AGENTS.md cares about: the
/// cheapest way to make a false positive go away is to delete the honest
/// sentence from the adapter's doc comment that explained the gap.
///
/// The lexer skips over whole literals rather than blanking them, because the
/// token this extracts *is* a string literal — the one immediately after the
/// call's open paren. A raw-string argument is accepted too; nothing in the
/// tree writes one, but reading it costs a line and refusing it would be a
/// silent miss of exactly the kind this function exists to prevent.
fn scan_not_implemented(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let needle: Vec<char> = NOT_IMPLEMENTED_CALL.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        if let Some(end) = end_of_literal(&chars, i) {
            i = end;
            continue;
        }
        if chars
            .get(i..)
            .is_none_or(|rest| !rest.starts_with(needle.as_slice()))
        {
            i += 1;
            continue;
        }
        let mut pos = i + needle.len();
        while chars.get(pos).is_some_and(|c| c.is_whitespace()) {
            pos += 1;
        }
        // `NotImplemented(_)` in a match arm and the enum declaration itself
        // reach this point with no literal to read, and name nothing.
        if let Some(token) = literal_content(&chars, pos) {
            out.push(token);
        }
        i += needle.len();
    }
    out
}

/// The text between the delimiters of the literal at `i`, if one starts
/// there. Escapes are returned as written: a token is an identifier path, so
/// one containing an escape is a bug worth seeing rather than decoding.
fn literal_content(chars: &[char], i: usize) -> Option<String> {
    let end = end_of_literal(chars, i)?;
    let open = chars.get(i..end)?;
    let quote = open.iter().position(|c| *c == '"')?;
    let hashes = open
        .get(..quote)
        .unwrap_or_default()
        .iter()
        .filter(|c| **c == '#')
        .count();
    let inner = open.get(quote + 1..end.checked_sub(i + 1 + hashes)?)?;
    Some(inner.iter().collect())
}

/// Where every library crate lives. Binaries (`backends/apps`) are exempt from
/// both halves of `verify-errors`: they are the *edge*, which is exactly where
/// ADR-0011 puts `anyhow`, and they consume `Classify` rather than implement it.
const LIBRARY_CRATES_DIR: &str = "backends/crates";

/// A type whose name ends in one of these is an error by this workspace's
/// naming convention, and ADR-0011 requires it to classify itself.
/// `Rejection` is here because axum's extractor vocabulary names them that
/// (`FromRequestParts::Rejection`), and `AuthRejection` reaches a merchant
/// through the same envelope every other error does.
const ERROR_SUFFIXES: [&str; 2] = ["Error", "Rejection"];

/// Every spelling of the `Classify` impl header a crate may legitimately use.
///
/// `crate::error::Classify` is `vpay-core` classifying its own leaves; the
/// other three are the re-export (`vpay_core::Classify`), the full path, and a
/// `use`d bare name. Matching text rather than types is the price of having no
/// dependencies here — see the module docs. A wrong-but-plausible spelling
/// fails the check loudly rather than passing silently, which is the safe
/// direction.
const CLASSIFY_IMPL_HEADERS: [&str; 4] = [
    "impl Classify for ",
    "impl vpay_core::Classify for ",
    "impl vpay_core::error::Classify for ",
    "impl crate::error::Classify for ",
];

/// Fail if a `pub` error type in a library crate does not implement
/// `vpay_core::error::Classify`, or if a library crate lists `anyhow` as a
/// runtime dependency.
///
/// Both halves enforce [ADR-0011](../../docs/adr/0011-error-modelling.md): an
/// error that classifies itself gets its HTTP status, retry policy, log
/// severity and process exit code derived once, so two boundaries can never
/// answer the same failure differently. An unclassified error would force the
/// nearest handler to invent an answer, which is the drift the ADR exists to
/// stop. `anyhow` in a library is the same failure in another shape: it erases
/// the type a payment path needs to branch on.
fn verify_errors(root: &Path) -> Result<(), String> {
    let crates_dir = root.join(LIBRARY_CRATES_DIR);
    let mut crate_dirs: Vec<PathBuf> = fs::read_dir(&crates_dir)
        .map_err(|e| format!("{LIBRARY_CRATES_DIR}: {e}"))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    crate_dirs.sort();

    // A moved or renamed tree would otherwise make this check pass by finding
    // nothing — the failure mode `verify-status` guards against with the same
    // instinct.
    if crate_dirs.is_empty() {
        return Err(format!(
            "{LIBRARY_CRATES_DIR} contains no crate directories"
        ));
    }

    let mut problems = Vec::new();
    let mut classified = 0usize;
    let mut delegated = 0usize;

    for crate_dir in &crate_dirs {
        let sources: Vec<(PathBuf, String)> = rust_sources(crate_dir)
            .into_iter()
            // Integration tests define no type that crosses a boundary, so an
            // error declared there classifies nothing. Their `impl`s are
            // skipped for the same reason: an impl that only exists under
            // `cargo test` would not satisfy a caller in production.
            .filter(|path| !path.components().any(|c| c.as_os_str() == "tests"))
            .map(|path| {
                let text = fs::read_to_string(&path).unwrap_or_default();
                (path, searchable(&text))
            })
            .collect();

        let mut seen = BTreeSet::new();
        for (path, text) in &sources {
            for name in scan_error_types(text) {
                if !seen.insert(name.clone()) {
                    continue;
                }
                if sources.iter().any(|(_, t)| has_classify_impl(t, &name)) {
                    classified += 1;
                    for (impl_path, impl_text) in &sources {
                        // Only the file that carries both the declaration and
                        // the impl can be checked — `undelegated_from_variants`
                        // needs the variants and the method bodies together —
                        // so it is also the only file that may contribute to
                        // the count. Counting a declaration whose impl lives
                        // elsewhere would print variants nothing verified.
                        if !has_classify_impl(impl_text, &name) {
                            continue;
                        }
                        let undelegated = undelegated_from_variants(impl_text, &name);
                        let swallowed: BTreeSet<&str> =
                            undelegated.iter().map(|(_, v)| v.as_str()).collect();
                        delegated += from_variants(impl_text, &name)
                            .iter()
                            .filter(|variant| !swallowed.contains(variant.as_str()))
                            .count();
                        for (method, variant) in undelegated {
                            problems.push(format!(
                                "{}: `{name}::{variant}` is `#[from]` but `Classify::{method}` \
                                 has no `Self::{variant}` arm — the wildcard would answer for \
                                 the leaf instead of delegating to it (ADR-0011)",
                                relative(root, impl_path),
                            ));
                        }
                    }
                } else {
                    problems.push(format!(
                        "{}: `{name}` has no `impl Classify` anywhere in `{}` (ADR-0011)",
                        relative(root, path),
                        crate_dir.file_name().unwrap_or_default().to_string_lossy(),
                    ));
                }
            }
        }

        let manifest_path = crate_dir.join("Cargo.toml");
        let Ok(manifest) = fs::read_to_string(&manifest_path) else {
            continue; // not a crate directory after all
        };
        if declares_dependency(&runtime_dependency_section(&manifest), "anyhow") {
            problems.push(format!(
                "{}: `anyhow` is a runtime dependency of a library crate; \
                 ADR-0011 confines it to `backends/apps/*` (and to [dev-dependencies])",
                relative(root, &manifest_path),
            ));
        }
    }

    if problems.is_empty() {
        println!(
            "verify-errors: ok — {classified} error type(s), all classified; \
             {delegated} `#[from]` variant(s) delegate every `Classify` method they \
             match on; anyhow confined to binaries"
        );
        Ok(())
    } else {
        Err(format!(
            "error-modelling violations:\n  - {}",
            problems.join("\n  - ")
        ))
    }
}

/// A path as written in the repo, so a failure message can be pasted into an
/// editor.
fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}

/// Drop comments and `#[cfg(test)]` items, then collapse whitespace runs to
/// one space.
///
/// Three reasons, all about not lying:
///
/// * a doc comment quoting `impl Classify for FooError` must not satisfy the
///   check — including a `/* */` one, which is why block comments go too;
/// * rustfmt is free to wrap a long `impl` header across lines, which a
///   line-based scan would miss;
/// * an `impl` that only exists under `cargo test` satisfies no caller in
///   production, and a type declared inside a test module reaches no
///   boundary. Both are removed here rather than tolerated, so the check
///   cannot be satisfied *or* tripped by test code.
///
/// Until 2026-09-05 only a *leading* `//` was stripped: comments were removed
/// by dropping whole lines, so a trailing one survived. That was a deliberate
/// trade — a line-based stripper cannot tell `// a comment` from the `//` in
/// `"https://…"`, and swallowing the rest of that line would have deleted
/// live code and made the check pass by finding nothing. [`strip_comments`]
/// removes the trade rather than the compromise: it lexes, so a `//` inside a
/// string literal is not a comment and every comment goes, wherever it sits.
fn searchable(text: &str) -> String {
    let without_comments = strip_comments(text);
    let without_tests = strip_cfg_test_items(&without_comments);
    let mut out = String::with_capacity(without_tests.len());
    let mut in_whitespace = false;
    for ch in without_tests.chars() {
        if ch.is_whitespace() {
            if !in_whitespace {
                out.push(' ');
                in_whitespace = true;
            }
        } else {
            out.push(ch);
            in_whitespace = false;
        }
    }
    out
}

/// Replace every comment — `//`, `///`, `//!`, `/* */`, `/** */`, nested or
/// not — with a space, leaving line breaks and every literal intact.
///
/// This is the lexer the three text-matching gates share, and the reason it
/// is a lexer rather than a pair of `contains` calls is that all four of the
/// non-code places a token can be written are indistinguishable from code by
/// text alone. A `//` inside a string literal opens no comment; a `"` inside
/// a comment opens no string; `*/` inside `r#"…"#` closes nothing; `'"'` is a
/// character, not a quote. Getting any one of those wrong fails in one of two
/// directions, and only one of them is loud: a stripper that deletes too much
/// makes a gate pass by finding nothing.
///
/// Literals are left *verbatim* rather than blanked, because the token
/// `verify-status` extracts lives inside one: emptying string literals would
/// turn `NotImplemented("mtn_momo::refund")` into `NotImplemented("")`. It is
/// [`scan_not_implemented`] that refuses to look *inside* a literal, by
/// lexing over the same [`end_of_literal`] this does.
fn strip_comments(text: &str) -> String {
    strip_comment_kinds(text, CommentKinds::All)
}

/// Replace only `/* … */` comments with a space, leaving `//` lines — and so
/// `///` and `//!` — exactly where they were.
///
/// `verify-docs` is the one caller that wants this: it *counts* doc lines, so
/// a stripper that removed them would report every file as having none.
fn strip_block_comments(text: &str) -> String {
    strip_comment_kinds(text, CommentKinds::BlocksOnly)
}

/// Which comments [`strip_comment_kinds`] removes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CommentKinds {
    /// Every comment. What the three gates want: prose satisfies nothing.
    All,
    /// Block comments only, `//` lines left verbatim. What `verify-docs`
    /// wants, because a `///` line is the thing it is counting.
    BlocksOnly,
}

/// The shared lexer. See [`strip_comments`] for why this is a lexer.
fn strip_comment_kinds(text: &str, kinds: CommentKinds) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while let Some(&c) = chars.get(i) {
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            let mut depth = 1usize;
            i += 2;
            while depth > 0 {
                let Some(&c) = chars.get(i) else { break };
                if c == '/' && chars.get(i + 1) == Some(&'*') {
                    depth += 1;
                    i += 2;
                } else if c == '*' && chars.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    i += 2;
                } else {
                    // Line breaks survive so the caller still sees the same
                    // lines; `strip_cfg_test_items` counts braces per item,
                    // not per line, but a human reading a failure does.
                    if c == '\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
            }
            out.push(' ');
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            let start = i;
            while chars.get(i).is_some_and(|c| *c != '\n') {
                i += 1;
            }
            match kinds {
                // A line comment kept verbatim must still not be re-lexed:
                // `// /*` opens nothing.
                CommentKinds::BlocksOnly => out.extend(chars.get(start..i).unwrap_or_default()),
                CommentKinds::All => out.push(' '),
            }
            continue; // the newline itself is pushed by the next iteration
        }
        if let Some(end) = end_of_literal(&chars, i) {
            out.extend(chars.get(i..end).unwrap_or_default());
            i = end;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// If a string, raw-string, byte-string, C-string or character literal starts
/// at `i`, the index just past its closing delimiter.
///
/// Returns `None` for anything else, including a *lifetime* — `&'a str` and
/// `'static` open no literal, and treating them as one would swallow every
/// character up to the next `'` in the file. That is the same
/// delete-too-much failure the module docs warn about, which is why the
/// character-literal arm demands a closing quote two or three positions on
/// rather than assuming one.
///
/// Prefixes (`b`, `c`, `r`, `br`, `cr`) only count when the character before
/// them is not an identifier character, so the `r` at the end of `four` opens
/// nothing.
fn end_of_literal(chars: &[char], i: usize) -> Option<usize> {
    let c = *chars.get(i)?;
    if c == '"' {
        return Some(end_of_quoted(chars, i + 1));
    }
    if c == '\'' {
        return end_of_char_literal(chars, i);
    }
    if !matches!(c, 'b' | 'c' | 'r') {
        return None;
    }
    if i.checked_sub(1)
        .and_then(|before| chars.get(before))
        .is_some_and(|c| c.is_alphanumeric() || *c == '_')
    {
        return None;
    }
    let mut pos = i;
    let mut raw = false;
    if matches!(chars.get(pos), Some('b' | 'c')) {
        pos += 1;
    }
    if chars.get(pos) == Some(&'r') {
        raw = true;
        pos += 1;
    }
    if raw {
        let hashes_start = pos;
        while chars.get(pos) == Some(&'#') {
            pos += 1;
        }
        let hashes = pos - hashes_start;
        if chars.get(pos) != Some(&'"') {
            return None;
        }
        return Some(end_of_raw(chars, pos + 1, hashes));
    }
    // `b'x'` and `c'x'` are not real Rust, but `b'x'` is; either way the
    // character-literal arm below is the one that answers for them.
    if chars.get(pos) == Some(&'\'') {
        return end_of_char_literal(chars, pos);
    }
    if chars.get(pos) != Some(&'"') {
        return None;
    }
    Some(end_of_quoted(chars, pos + 1))
}

/// The index just past the `"` that closes a non-raw string opened at `from`,
/// honouring backslash escapes. An unterminated literal ends at end of input
/// rather than panicking: a file that does not compile must not crash a gate.
fn end_of_quoted(chars: &[char], from: usize) -> usize {
    let mut pos = from;
    while let Some(&c) = chars.get(pos) {
        pos += 1;
        if c == '\\' {
            pos += 1;
        } else if c == '"' {
            return pos;
        }
    }
    chars.len()
}

/// The index just past the `"#…#` that closes a raw string opened at `from`
/// with `hashes` hashes. No escapes exist inside one, which is precisely why
/// `r#"…*/…"#` is not a comment and `r"…\"` ends at the quote.
fn end_of_raw(chars: &[char], from: usize, hashes: usize) -> usize {
    let mut pos = from;
    while let Some(&c) = chars.get(pos) {
        if c == '"' && (1..=hashes).all(|n| chars.get(pos + n) == Some(&'#')) {
            return pos + 1 + hashes;
        }
        pos += 1;
    }
    chars.len()
}

/// The index just past a character literal opening at `i`, or `None` if `i`
/// opens a lifetime instead.
///
/// The two are told apart the way rustc's lexer does it: `'\` is always an
/// escape and therefore a literal, and otherwise a literal is exactly the
/// case where the quote closes two positions on (`'a'`). Everything else —
/// `'a`, `'static` — is a lifetime and stays code.
fn end_of_char_literal(chars: &[char], i: usize) -> Option<usize> {
    if chars.get(i + 1) == Some(&'\\') {
        let mut pos = i + 2;
        // One escaped character, then anything up to the closing quote:
        // `'\''`, `'\\'` and `'\u{27}'` all end at the next `'` after it.
        pos += 1;
        while let Some(&c) = chars.get(pos) {
            pos += 1;
            if c == '\'' {
                return Some(pos);
            }
        }
        return Some(chars.len());
    }
    if chars.get(i + 1).is_some() && chars.get(i + 2) == Some(&'\'') {
        return Some(i + 3);
    }
    None
}

/// Delete every item annotated `#[cfg(test)]`, body and all.
///
/// The scan that follows must not see test code at all: a `pub enum
/// FooError` declared in a test module reaches no boundary and needs no
/// classification, and — the direction that actually matters — an
/// `impl Classify for FooError` written inside `#[cfg(test)] mod tests`
/// would satisfy this check while satisfying no caller in production.
///
/// Deletes from the attribute to the end of the item: to the matching `}` of
/// the item's first block (`mod tests { .. }`, a function body), or to the
/// terminating `;` if one comes first (`#[cfg(test)] use ...;`). String
/// literals are skipped while counting, because a test containing
/// `from_str("{")` would otherwise unbalance the count and swallow the rest
/// of the file.
fn strip_cfg_test_items(text: &str) -> String {
    let bytes: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if let Some(after_attr) = match_cfg_test(&bytes, i) {
            i = end_of_cfg_test_item(&bytes, after_attr);
            continue;
        }
        if let Some(c) = bytes.get(i) {
            out.push(*c);
        }
        i += 1;
    }
    out
}

/// If `#[cfg(test)]` starts at `i`, the index just past it. Whitespace
/// between the tokens is allowed, because this runs before whitespace is
/// collapsed and nothing guarantees rustfmt's spelling forever.
fn match_cfg_test(chars: &[char], i: usize) -> Option<usize> {
    let mut pos = i;
    for token in ["#", "[", "cfg", "("] {
        while chars.get(pos).is_some_and(|c| c.is_whitespace()) {
            pos += 1;
        }
        for expected in token.chars() {
            if chars.get(pos) != Some(&expected) {
                return None;
            }
            pos += 1;
        }
    }
    // Capture the balanced predicate inside `cfg( ... )`.
    let start = pos;
    let mut depth = 1usize;
    while let Some(&c) = chars.get(pos) {
        pos += 1;
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
    }
    if depth != 0 {
        return None;
    }
    let predicate: String = chars.get(start..pos.saturating_sub(1))?.iter().collect();
    while chars.get(pos).is_some_and(|c| c.is_whitespace()) {
        pos += 1;
    }
    if chars.get(pos) != Some(&']') {
        return None;
    }
    pos += 1;
    if cfg_predicate_is_test_gated(&predicate) {
        Some(pos)
    } else {
        None
    }
}

/// Whether a `cfg(...)` predicate compiles the item *only* under `cargo
/// test` for at least one of its branches: bare `test`, `any(test, ..)`,
/// `all(test, ..)`, at any nesting — but never `not(test)`, which is the
/// *production*-only spelling. An impl gated this way cannot satisfy a
/// production caller, so the scanner treats it as absent. Deliberately
/// textual: the alternative is a `cfg` expression parser, and this check
/// only needs to refuse the spellings a reviewer actually tried
/// (`any(test, feature = "unused")` slipped past the literal-`test` match).
fn cfg_predicate_is_test_gated(predicate: &str) -> bool {
    let compact: String = predicate.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.contains("not(test)") {
        return false;
    }
    compact
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .any(|token| token == "test")
}

/// The index just past the item that `#[cfg(test)]` at `start` annotates.
fn end_of_cfg_test_item(chars: &[char], start: usize) -> usize {
    let mut depth = 0usize;
    let mut i = start;
    let mut in_string = false;
    let mut in_char = false;
    let mut escaped = false;
    while i < chars.len() {
        let Some(&c) = chars.get(i) else { break };
        i += 1;
        if escaped {
            escaped = false;
            continue;
        }
        if in_string || in_char {
            match c {
                '\\' => escaped = true,
                '"' if in_string => in_string = false,
                '\'' if in_char => in_char = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            // A lifetime (`'a`) is not a char literal; only treat `'` as one
            // when the character after next closes it.
            '\'' if chars.get(i + 1) == Some(&'\'') || chars.get(i) == Some(&'\\') => {
                in_char = true;
            }
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return i;
                }
            }
            ';' if depth == 0 => return i,
            _ => {}
        }
    }
    chars.len()
}

/// Every `pub enum`/`pub struct` that is an error: one that derives
/// `thiserror::Error`, or one whose name says so.
///
/// The derive is the primary signal and the naming convention is the
/// backstop, not the other way round. Names miss: `UnknownCurrency` is a
/// `thiserror` enum that crosses the boundary and reaches a merchant through
/// the same envelope every other error does, and a suffix-only scan had
/// never seen it. Derives miss too — a hand-written `impl std::error::Error`
/// has no derive — so both are kept.
///
/// `pub` only: a private or `pub(crate)` type cannot reach a boundary, so
/// nothing outside its module has to classify it. Input must have been
/// through [`searchable`], which has already removed comments and
/// `#[cfg(test)]` items.
fn scan_error_types(searchable_text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for keyword in ["pub enum ", "pub struct "] {
        for (i, m) in searchable_text.match_indices(keyword) {
            // `pub(crate) enum` does not contain "pub enum", but guard the
            // left edge anyway so a longer identifier ending in "pub" cannot
            // produce a phantom match.
            if searchable_text[..i]
                .chars()
                .next_back()
                .is_some_and(is_ident_char)
            {
                continue;
            }
            let name: String = searchable_text[i + m.len()..]
                .chars()
                .take_while(|c| is_ident_char(*c))
                .collect();
            if name.is_empty() {
                continue;
            }
            if ERROR_SUFFIXES.iter().any(|s| name.ends_with(s)) || derives_error(searchable_text, i)
            {
                out.push(name);
            }
        }
    }
    out
}

/// Whether the attribute block immediately above the declaration at
/// `decl_start` contains a `derive` naming `Error`.
///
/// Walks backwards over consecutive `#[..]` attributes, because the derive is
/// rarely the last one (`#[derive(Debug, thiserror::Error)]` then
/// `#[error("unknown currency: {0}")]` then the declaration). Stops at the
/// first thing that is not an attribute, so a derive on an *unrelated*
/// earlier item cannot bleed onto this one.
fn derives_error(searchable_text: &str, decl_start: usize) -> bool {
    let mut before = &searchable_text[..decl_start];
    loop {
        before = before.trim_end();
        if !before.ends_with(']') {
            return false;
        }
        let Some(open) = matching_open_bracket(before) else {
            return false;
        };
        let Some(attribute) = before.get(open + 1..before.len() - 1) else {
            return false;
        };
        // `#[..]`, not `[..]` — an index expression or a slice type is not
        // an attribute.
        if !before[..open].trim_end().ends_with('#') {
            return false;
        }
        if attribute_derives_error(attribute) {
            return true;
        }
        before = &before[..before[..open].trim_end().len() - 1];
    }
}

/// The byte index of the `[` matching the `]` that ends `text`.
fn matching_open_bracket(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in text.char_indices().rev() {
        match c {
            ']' => depth += 1,
            '[' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Whether an attribute's body (`derive(Debug, thiserror::Error)`) derives
/// something whose final path segment is `Error`.
///
/// Both spellings count: `thiserror::Error` and a bare `Error` brought in by
/// a `use`. A trait merely *named* like one (`ErrorKind`) does not — the
/// segment must be exactly `Error`.
fn attribute_derives_error(attribute: &str) -> bool {
    let attribute = attribute.trim();
    let Some(list) = attribute
        .strip_prefix("derive")
        .map(str::trim_start)
        .and_then(|rest| rest.strip_prefix('('))
        .and_then(|rest| rest.strip_suffix(')'))
    else {
        return false;
    };
    list.split(',')
        .map(str::trim)
        .any(|path| path.rsplit("::").next().is_some_and(|last| last == "Error"))
}

/// The five methods of `Classify`, in the order the trait declares them.
///
/// A composite that `#[from]`s a leaf must delegate *each* of them (ADR-0011,
/// "Composites do not re-classify"): `category` alone is not enough, because
/// the other four have category-derived defaults that would quietly overrule
/// the leaf's own overrides — `ProviderError::Rejected`'s `public_message`,
/// `Unsupported`'s severity.
const CLASSIFY_METHODS: [&str; 5] = ["category", "code", "retry", "severity", "public_message"];

/// The `{ … }` that starts at or after `from`, balanced, without the braces.
///
/// String literals are honoured: a `#[error("a { b")]` inside the block must
/// not unbalance it.
fn balanced_block(text: &str, from: usize) -> Option<&str> {
    balanced_delimited(text, from, '{', '}')
}

/// The `open … close` pair that starts at or after `from`, balanced, without
/// the delimiters.
///
/// Generalised out of [`balanced_block`] when [`declaration_shape`] needed the
/// same walk over `( … )` to read a tuple struct's field types. The brace
/// spelling is the only one the older gates use and is kept as its own
/// function so their call sites still read as what they are.
fn balanced_delimited(text: &str, from: usize, open_char: char, close_char: char) -> Option<&str> {
    let open = from + text.get(from..)?.find(open_char)?;
    let body_start = open + open_char.len_utf8();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (offset, c) in text.get(open..)?.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        if c == '"' {
            in_string = true;
            continue;
        }
        if c == open_char {
            depth += 1;
        } else if c == close_char {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return text.get(body_start..open + offset);
            }
        }
    }
    None
}

/// The body of the first item whose declaration starts with `header`.
fn item_body<'a>(searchable_text: &'a str, header: &str) -> Option<&'a str> {
    let at = searchable_text.find(header)?;
    balanced_block(searchable_text, at)
}

/// Every variant of `enum name` that carries a `#[from]` field.
///
/// Text-scanned like the rest of this file, tracking bracket depth so a
/// `#[from]` on a field is attributed to the variant that encloses it and a
/// nested type never reads as a variant name.
fn from_variants(searchable_text: &str, name: &str) -> Vec<String> {
    let Some(body) = item_body(searchable_text, &format!("pub enum {name} ")) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    let mut current: Option<String> = None;
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    let mut ident_start: Option<usize> = None;
    for (offset, c) in body.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        if let Some(start) = ident_start
            && !is_ident_char(c)
        {
            if let Some(ident) = body.get(start..offset)
                && ident.starts_with(char::is_uppercase)
            {
                current = Some(ident.to_owned());
            }
            ident_start = None;
        }
        match c {
            '"' => in_string = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '#' if depth > 0 => {
                if body
                    .get(offset..)
                    .is_some_and(|rest| rest.starts_with("#[from]"))
                    && let Some(variant) = &current
                    && !out.contains(variant)
                {
                    out.push(variant.clone());
                }
            }
            _ => {
                if depth == 0 && ident_start.is_none() && (c.is_alphabetic() || c == '_') {
                    ident_start = Some(offset);
                }
            }
        }
    }
    out
}

/// Every spelling of "this method's answer depends on which variant `self`
/// is", so a method that discriminates cannot escape the check below by
/// discriminating in a form the scan does not know.
///
/// `match self` was the only form recognised when the check landed, which
/// made the whole rule opt-out: writing the same ladder as `if let
/// Self::A(e) = self { … } else { … }` or `matches!(self, Self::A(_))`
/// silently exempted the method, and an `else` branch answers for an
/// unnamed leaf exactly as a `_ =>` arm does. `match *self` is here for the
/// same reason — it is the ordinary spelling when the arms bind by value.
const SELF_DISCRIMINATING_FORMS: [&str; 5] = [
    "match self",
    "match *self",
    "match &self",
    "if let Self::",
    "matches!(self",
];

/// Every `#[from]` variant that a `Classify` method which discriminates on
/// `self` does not name.
///
/// The failure this catches: a new `#[from] SomeLeaf` variant added to
/// `ApiError` or `JobError` compiles the moment the existing `_ =>` arm
/// swallows it, and the leaf's own `code`/`retry`/`severity` are silently
/// replaced by the category default — the drift ADR-0011's "composites do not
/// re-classify" exists to stop, and the one kind of ADR-0011 violation that
/// produces no compiler error.
///
/// Only methods that discriminate on `self` (any of
/// [`SELF_DISCRIMINATING_FORMS`]) are checked: a `Classify` impl
/// that answers the same thing for every variant (`RailFailure::category`)
/// has no wildcard to hide in, and a method the impl does not define at all
/// inherits the category-derived default, which is decided by `category` —
/// itself checked here.
fn undelegated_from_variants(searchable_text: &str, name: &str) -> Vec<(String, String)> {
    let variants = from_variants(searchable_text, name);
    if variants.is_empty() {
        return Vec::new();
    }
    let Some(impl_body) = CLASSIFY_IMPL_HEADERS
        .iter()
        .find_map(|header| item_body(searchable_text, &format!("{header}{name} ")))
    else {
        return Vec::new();
    };

    let mut problems = Vec::new();
    for method in CLASSIFY_METHODS {
        let Some(body) = item_body(impl_body, &format!("fn {method}(")) else {
            continue;
        };
        if !SELF_DISCRIMINATING_FORMS
            .iter()
            .any(|form| body.contains(form))
        {
            continue;
        }
        for variant in &variants {
            if !body.contains(&format!("Self::{variant}")) {
                problems.push((method.to_owned(), variant.clone()));
            }
        }
    }
    problems
}

/// Whether this file implements `Classify` for `name`, in any of the spellings
/// a crate here may use.
fn has_classify_impl(searchable_text: &str, name: &str) -> bool {
    CLASSIFY_IMPL_HEADERS.iter().any(|header| {
        let needle = format!("{header}{name}");
        searchable_text.match_indices(&needle).any(|(i, m)| {
            // `impl Classify for LedgerError` must not be satisfied by
            // `impl Classify for LedgerErrorKind`.
            !searchable_text[i + m.len()..]
                .chars()
                .next()
                .is_some_and(is_ident_char)
        })
    })
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether a manifest section declares a dependency on `name`.
///
/// Tighter than a bare `starts_with`: `anyhow` is a short name and a
/// hypothetical `anyhow-derive` is a different crate. Accepts both TOML
/// spellings (`name = "1"`, `name.workspace = true`).
fn declares_dependency(section: &str, name: &str) -> bool {
    section.lines().any(|line| {
        line.trim_start()
            .strip_prefix(name)
            .and_then(|rest| rest.chars().next())
            .is_some_and(|c| c == ' ' || c == '=' || c == '.')
    })
}

fn rust_sources(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "target") {
                continue;
            }
            out.extend(rust_sources(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// declarations — shared by verify-serde and verify-repositories
// ---------------------------------------------------------------------------

/// What `#[serde(rename_all = …)]` would actually rename on a declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeclShape {
    /// `struct X { a: A }` — the attribute renames the fields.
    NamedFields,
    /// `enum X { A, B }` — the attribute renames the variants.
    Variants,
    /// `struct X(A);` or `struct X;` — a tuple or unit struct. Nothing it
    /// serialises carries a name, so the attribute would rename nothing and
    /// requiring it would be a rule about characters rather than about a wire.
    Unnameable,
}

/// A `struct`/`enum` declaration found by text scan.
#[derive(Debug)]
struct Declaration<'a> {
    name: String,
    /// 1-based, so a violation can be pasted into an editor.
    line: usize,
    /// Byte index of the `struct`/`enum` keyword, for the attribute walk.
    at: usize,
    shape: DeclShape,
    /// The delimited content: a braced body's fields or variants, or a tuple
    /// struct's parenthesised types. `None` for a unit struct.
    body: Option<&'a str>,
}

/// Every `struct`/`enum` declared in `text`.
///
/// `text` must have been through [`strip_comments`] and
/// [`blank_cfg_test_items`], which between them remove every comment and
/// every `#[cfg(test)]` item *without moving a line*: the two gates that read
/// this print `file:line`, so a stripper that deleted characters would point
/// every violation after it at the wrong place.
///
/// String literals are left as written, which is the same trade
/// [`scan_not_implemented`] makes and for a related reason — `verify-serde`'s
/// rule is about `rename_all = "snake_case"`, and the value is a literal that
/// blanking would erase. The cost is that a `"pub struct Foo"` written inside
/// a string in production code would be scanned as a declaration. That fails
/// loudly (a violation naming a line a human can read) rather than silently,
/// which is the safe direction; nothing in `backends/crates` writes one today.
fn declarations(text: &str) -> Vec<Declaration<'_>> {
    let mut out = Vec::new();
    for keyword in ["struct", "enum"] {
        for (i, _) in text.match_indices(keyword) {
            if text
                .get(..i)
                .and_then(|before| before.chars().next_back())
                .is_some_and(is_ident_char)
            {
                continue;
            }
            let Some(rest) = text.get(i + keyword.len()..) else {
                continue;
            };
            // A keyword is a whole word: `structural` declares nothing.
            if rest.chars().next().is_some_and(is_ident_char) {
                continue;
            }
            let gap = rest.len() - rest.trim_start().len();
            let name: String = rest
                .trim_start()
                .chars()
                .take_while(|c| is_ident_char(*c))
                .collect();
            if name.is_empty() {
                continue;
            }
            let after_name = i + keyword.len() + gap + name.len();
            let (shape, body) = declaration_shape(text, after_name, keyword == "enum");
            out.push(Declaration {
                line: text.get(..i).unwrap_or_default().matches('\n').count() + 1,
                name,
                at: i,
                shape,
                body,
            });
        }
    }
    out.sort_by(|a, b| a.line.cmp(&b.line).then_with(|| a.name.cmp(&b.name)));
    out
}

/// What the declaration whose name ends at `after_name` is shaped like, and
/// its delimited content.
///
/// `<>` depth is tracked so a generic parameter list (`struct Req<'a> {`) is
/// crossed rather than mistaken for the body, and a `where` clause is crossed
/// because the search is for the first delimiter at depth zero.
fn declaration_shape(text: &str, after_name: usize, is_enum: bool) -> (DeclShape, Option<&str>) {
    let mut depth = 0usize;
    let mut i = after_name;
    while let Some(c) = text.get(i..).and_then(|rest| rest.chars().next()) {
        match c {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            '{' if depth == 0 => {
                let shape = if is_enum {
                    DeclShape::Variants
                } else {
                    DeclShape::NamedFields
                };
                return (shape, balanced_block(text, i));
            }
            // A tuple struct's fields have no names and a unit struct has no
            // fields; there is nothing for `rename_all` to rename either way.
            // The content is still returned, because `verify-repositories`
            // asks what a declaration *holds* rather than what it names.
            '(' if depth == 0 => {
                return (DeclShape::Unnameable, balanced_delimited(text, i, '(', ')'));
            }
            ';' if depth == 0 => return (DeclShape::Unnameable, None),
            _ => {}
        }
        i += c.len_utf8();
    }
    (DeclShape::Unnameable, None)
}

/// The byte index at which the declaration whose keyword sits at `keyword`
/// begins: the start of its visibility, if it has one.
///
/// Needed because [`attribute_block_before`] walks backwards over `#[..]`
/// blocks, and `#[derive(Serialize)] pub struct X` puts the word `pub`
/// between the attribute and the keyword — a walk that started at `struct`
/// would find no attribute at all and quietly scan nothing.
fn declaration_start(text: &str, keyword: usize) -> usize {
    let before = text.get(..keyword).unwrap_or_default().trim_end();
    // `pub(crate)`, `pub(super)`, `pub(in a::b)`.
    let head = if before.ends_with(')') {
        match matching_open_paren(before) {
            Some(open) => before.get(..open).unwrap_or_default().trim_end(),
            None => return keyword,
        }
    } else {
        before
    };
    let Some(stem) = head.strip_suffix("pub") else {
        return keyword;
    };
    if stem.chars().next_back().is_some_and(is_ident_char) {
        return keyword;
    }
    stem.len()
}

/// The byte index of the `(` matching the `)` that ends `text`.
///
/// [`matching_open_bracket`] for parentheses; kept separate rather than
/// generalised so each reads as the one delimiter it is about.
fn matching_open_paren(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in text.char_indices().rev() {
        match c {
            ')' => depth += 1,
            '(' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// The bodies of the consecutive `#[..]` attributes immediately above
/// `decl_start`, joined and whitespace-normalised.
///
/// Stops at the first thing that is not an attribute, so a `derive` on an
/// unrelated earlier item cannot bleed onto this declaration —
/// [`derives_error`]'s rule, generalised from "does this block derive `Error`"
/// to "what does this block say", because standard 3 asks two questions of the
/// same block.
fn attribute_block_before(text: &str, decl_start: usize) -> String {
    let mut before = text.get(..decl_start).unwrap_or_default();
    let mut collected: Vec<&str> = Vec::new();
    loop {
        before = before.trim_end();
        if !before.ends_with(']') {
            break;
        }
        let Some(open) = matching_open_bracket(before) else {
            break;
        };
        let Some(body) = before.get(open + 1..before.len() - 1) else {
            break;
        };
        let head = before.get(..open).unwrap_or_default().trim_end();
        // `#[..]`, not `[..]` and not the `#![..]` of a module attribute.
        let Some(stem) = head.strip_suffix('#') else {
            break;
        };
        collected.push(body);
        before = stem;
    }
    collected.reverse();
    normalise_whitespace(&collected.join(" "))
}

/// Whitespace runs collapsed to one space, so an attribute rustfmt wrapped
/// across three lines matches the same way one written on a single line does.
fn normalise_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---------------------------------------------------------------------------
// verify-serde
// ---------------------------------------------------------------------------

/// The document whose exemption table this gate reads.
///
/// The table lives in the ADR rather than in a constant here for the reason
/// [`verify_status`] reads `docs/status.md` and [`verify_sdk_parity`] reads
/// the parity matrix: the list a human is asked to justify an exception in
/// should be the list the build checks, or the two drift and only one of them
/// is read.
/// The folder of data files holding the exemption table, one slice per file.
const SERDE_ADR: &str = "schemas/serde-exemptions";

/// The first header cell that marks the exemption table in [`SERDE_ADR`].
///
/// A marker rather than "every table in the ADR", for [`PARITY_TABLE_MARKER`]'s
/// reason: the document carries other tables, and a check that read those as
/// exemptions would either fail on prose or push the prose out of the ADR.
const SERDE_EXEMPTION_MARKER: &str = "Type";

/// The one spelling of standard 3, whitespace-normalised.
const SNAKE_CASE_RENAME_ALL: &str = "rename_all = \"snake_case\"";

/// One type that derives `Serialize` or `Deserialize`, and everything the
/// rule needs to know about it.
#[derive(Debug)]
struct SerdeType {
    name: String,
    line: usize,
    shape: DeclShape,
    /// The value of the type's own `rename_all`, or `None` if it carries none.
    rename_all: Option<String>,
    /// Whether every field or variant carries its own
    /// `#[serde(rename = "…")]`, which pins each wire name exactly and makes
    /// a blanket `rename_all` inert.
    every_member_renamed: bool,
}

impl SerdeType {
    /// The three ways standard 3 is satisfied, in the order the ADR states
    /// them.
    ///
    /// A `rename_all` that is *not* `snake_case` does not comply on its own:
    /// it is a deliberate choice about somebody else's wire, and the ADR wants
    /// that choice written down in the exemption table where a reviewer sees
    /// it. It does comply when every member is renamed explicitly as well,
    /// because then the blanket attribute renames nothing.
    fn complies(&self) -> bool {
        if self.rename_all.as_deref() == Some("snake_case") {
            return true;
        }
        self.shape == DeclShape::Unnameable || self.every_member_renamed
    }
}

/// One row of [`SERDE_ADR`]'s exemption table.
#[derive(Debug)]
struct SerdeExemption {
    type_name: String,
    file: String,
    reason: String,
    /// Repo-relative path of the file the row is in.
    doc: String,
    /// 1-based line of the row in that file.
    line: usize,
}

/// Fail if a serialisable type in a library crate neither spells the
/// workspace's wire convention nor is exempted, **or** if the ADR exempts a
/// type that does not need it.
///
/// Standard 3 ([ADR-0016](../../docs/adr/0016-engineering-standards.md)):
/// every type deriving `Serialize`/`Deserialize` under `backends/crates/*/src`
/// carries `#[serde(rename_all = "snake_case")]`, or renames every
/// field/variant explicitly, or is listed in the ADR's exemption table with a
/// reason.
///
/// # Why the gate runs in both directions
///
/// [`verify_status`] learned this the expensive way: the direction that rots
/// is the one nobody exercises. A missing attribute fails the moment someone
/// adds a type, which is loud. A *stale exemption* fails never — it sits in
/// the ADR describing a decision the code has already reversed, and the next
/// person reads it as current. So an exemption naming a type that now
/// complies, or a type that no longer exists, is a violation too.
///
/// # What it deliberately does not check
///
/// Whether a *reason* is a good one. "models MTN's camelCase Collections
/// wire" and "too many to fix" are both non-empty strings and no gate can
/// tell them apart; that is a reviewer's job, and the table exists to put the
/// sentence where a reviewer will see it. The gate only refuses a blank one.
///
/// Visibility is not part of the rule, and that is deliberate.
/// [`verify_errors`] scans `pub` types only, because a `pub(crate)` error
/// reaches no boundary — but a `pub(crate)` type with a `Serialize` derive
/// reaches a *rail*, and `vpay-adapter-mtn-momo`'s entire wire module is
/// `pub(crate)`. A wire does not care what Rust thinks of a type's visibility.
fn verify_serde(root: &Path) -> Result<(), String> {
    let crates_dir = root.join(LIBRARY_CRATES_DIR);
    let mut crate_dirs: Vec<PathBuf> = fs::read_dir(&crates_dir)
        .map_err(|e| format!("{LIBRARY_CRATES_DIR}: {e}"))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    crate_dirs.sort();
    if crate_dirs.is_empty() {
        return Err(format!(
            "{LIBRARY_CRATES_DIR} contains no crate directories"
        ));
    }

    let files = read_data_folder(root, SERDE_ADR).map_err(|e| {
        format!("{e} (the exemption table is mandatory — it is what this gate reads)")
    })?;
    let exemptions: Vec<SerdeExemption> = files
        .iter()
        .flat_map(|(file, text)| serde_exemptions(file, text))
        .collect();

    let mut problems = Vec::new();
    let mut compliant = 0usize;
    let mut exempted = 0usize;
    let mut used: BTreeSet<(String, String)> = BTreeSet::new();

    for crate_dir in &crate_dirs {
        let mut sources: Vec<PathBuf> = rust_sources(crate_dir)
            .into_iter()
            // `src/` only. A crate's own `tests/` serialises fixtures, and a
            // fixture names nothing on a wire anyone reaches.
            .filter(|path| path.components().any(|c| c.as_os_str() == "src"))
            .collect();
        sources.sort();
        for path in sources {
            let text = fs::read_to_string(&path).unwrap_or_default();
            let scanned = blank_cfg_test_items(&strip_comments(&text));
            let file = relative(root, &path);
            for found in scan_serde_types(&scanned) {
                let exemption = exemptions
                    .iter()
                    .find(|e| e.file == file && e.type_name == found.name);
                if let Some(exemption) = exemption {
                    used.insert((file.clone(), found.name.clone()));
                    if found.complies() {
                        compliant += 1;
                        problems.push(format!(
                            "{}:{}: `{}` ({file}:{}) is exempted but complies — delete \
                             the row; an exemption nobody needs is a decision the ADR describes \
                             and the code has already reversed",
                            exemption.doc, exemption.line, found.name, found.line,
                        ));
                        continue;
                    }
                    exempted += 1;
                    if exemption.reason.trim().is_empty() {
                        problems.push(format!(
                            "{}:{}: the exemption for `{}` carries no reason",
                            exemption.doc, exemption.line, found.name,
                        ));
                    }
                    continue;
                }
                if found.complies() {
                    compliant += 1;
                    continue;
                }
                problems.push(format!(
                    "{file}:{}: `{}` derives serde but carries no \
                     `#[serde({SNAKE_CASE_RENAME_ALL})]`, does not rename every {}, and is not \
                     in the exemption table in {SERDE_ADR} (ADR-0016, standard 3)",
                    found.line,
                    found.name,
                    match found.shape {
                        DeclShape::Variants => "variant",
                        _ => "field",
                    },
                ));
            }
        }
    }

    for exemption in &exemptions {
        if !used.contains(&(exemption.file.clone(), exemption.type_name.clone())) {
            problems.push(format!(
                "{}:{}: the exemption names `{}` in `{}`, and this gate found no such \
                 serialisable type there",
                exemption.doc, exemption.line, exemption.type_name, exemption.file,
            ));
        }
    }

    if problems.is_empty() {
        println!(
            "verify-serde: ok — {compliant} serialisable type(s) spell the workspace's wire \
             convention, {exempted} exempted with a reason in {SERDE_ADR}"
        );
        Ok(())
    } else {
        Err(format!(
            "serde convention violations:\n  - {}",
            problems.join("\n  - ")
        ))
    }
}

/// The rows of [`SERDE_ADR`]'s exemption table.
///
/// Takes the document text rather than reading it, so the parser can be
/// driven over tables this repository does not have — a row for a type that
/// was deleted, a row with no reason.
fn serde_exemptions(file: &str, doc: &str) -> Vec<SerdeExemption> {
    let lines: Vec<&str> = doc.lines().collect();
    let mut out = Vec::new();
    let mut i = 0usize;

    while i < lines.len() {
        let Some(header) = lines.get(i).and_then(|l| table_row(l)) else {
            i += 1;
            continue;
        };
        if header.first().map(String::as_str) != Some(SERDE_EXEMPTION_MARKER) || header.len() < 3 {
            i += 1;
            continue;
        }
        let Some(separator) = lines.get(i + 1).and_then(|l| table_row(l)) else {
            i += 1;
            continue;
        };
        if separator.len() != header.len() || !separator.iter().all(|c| is_separator_cell(c)) {
            i += 1;
            continue;
        }

        let mut j = i + 2;
        while let Some(cells) = lines.get(j).and_then(|l| table_row(l)) {
            let unwrapped = |n: usize| -> String {
                cells
                    .get(n)
                    .map(|raw| {
                        code_spans(raw)
                            .into_iter()
                            .next()
                            .unwrap_or_else(|| raw.clone())
                    })
                    .unwrap_or_default()
            };
            out.push(SerdeExemption {
                type_name: unwrapped(0),
                file: unwrapped(1),
                reason: cells.get(2).cloned().unwrap_or_default(),
                doc: file.to_owned(),
                line: j + 1,
            });
            j += 1;
        }
        i = j;
    }

    out
}

/// Every declaration in `text` that derives `Serialize` or `Deserialize`.
fn scan_serde_types(text: &str) -> Vec<SerdeType> {
    declarations(text)
        .into_iter()
        .filter_map(|declaration| {
            let attributes = attribute_block_before(text, declaration_start(text, declaration.at));
            if !derives_serde(&attributes) {
                return None;
            }
            Some(SerdeType {
                name: declaration.name,
                line: declaration.line,
                shape: declaration.shape,
                rename_all: rename_all_value(&attributes),
                every_member_renamed: declaration.body.is_none_or(every_member_renamed),
            })
        })
        .collect()
}

/// Whether an attribute block derives `Serialize` or `Deserialize`.
///
/// Both spellings count — a bare `Serialize` brought in by a `use`, and the
/// qualified `serde::Serialize` — and only the final path segment is compared,
/// the same rule [`attribute_derives_error`] applies to `Error`.
fn derives_serde(attributes: &str) -> bool {
    derive_entries(attributes).iter().any(|path| {
        path.rsplit("::")
            .next()
            .is_some_and(|last| last == "Serialize" || last == "Deserialize")
    })
}

/// Whether an attribute block derives `Debug`.
///
/// Only the final path segment is compared, so `Debug`, `fmt::Debug`,
/// `std::fmt::Debug` and `core::fmt::Debug` all count — the rule
/// [`derives_serde`] applies to `Serialize`. A bare `== "Debug"` let a
/// registered type undo its protection by spelling the derive out, with the
/// gate green (found in review of PR #268, confirmed by mutation).
fn derives_debug(attributes: &str) -> bool {
    derive_entries(attributes).iter().any(|path| {
        path.rsplit("::")
            .next()
            .is_some_and(|last| last.trim() == "Debug")
    })
}

/// Every path named inside a `derive(..)` in an attribute block.
fn derive_entries(attributes: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = attributes;
    while let Some(at) = rest.find("derive") {
        let Some(after) = rest.get(at + "derive".len()..) else {
            break;
        };
        let trimmed = after.trim_start();
        let Some(list) = trimmed.strip_prefix('(') else {
            rest = after;
            continue;
        };
        let end = list.find(')').unwrap_or(list.len());
        out.extend(
            list.get(..end)
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|entry| !entry.is_empty())
                .map(str::to_owned),
        );
        rest = list.get(end..).unwrap_or_default();
    }
    out
}

/// The value of a `#[serde(rename_all = "…")]` in an attribute block, if any.
///
/// Both spacings are read. The block has been through
/// [`normalise_whitespace`], so `rename_all = "` is what rustfmt produces;
/// `rename_all="` is accepted too because an attribute's interior is not
/// rustfmt's to normalise.
fn rename_all_value(attributes: &str) -> Option<String> {
    for opening in ["rename_all = \"", "rename_all=\""] {
        let Some(at) = attributes.find(opening) else {
            continue;
        };
        let after = attributes.get(at + opening.len()..)?;
        let end = after.find('"')?;
        return after.get(..end).map(str::to_owned);
    }
    None
}

/// Whether every field or variant in a declaration body carries its own
/// `#[serde(rename = "…")]`.
///
/// The second of standard 3's three ways to comply: a type that pins every
/// wire name exactly needs no blanket rule, because there is nothing left for
/// a blanket rule to decide. An empty body satisfies it vacuously, which is
/// the honest answer — a struct with no fields serialises no names.
fn every_member_renamed(body: &str) -> bool {
    let members = top_level_members(body);
    members.iter().all(|member| {
        let normalised = normalise_whitespace(member);
        normalised.contains("rename = \"") || normalised.contains("rename=\"")
    })
}

/// The `,`-separated members of a declaration body, each carrying whatever
/// attributes were written above it.
///
/// Depth is tracked through `()`, `[]`, `{}` and `<>` so the comma in
/// `Option<Map<String, Value>>` or in `#[serde(default, rename = "x")]` does
/// not split a member in two, and literals are skipped ([`end_of_literal`])
/// so an `#[error("a, b")]` does not either.
fn top_level_members(body: &str) -> Vec<String> {
    let chars: Vec<char> = body.chars().collect();
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    let mut i = 0usize;
    while let Some(&c) = chars.get(i) {
        if let Some(end) = end_of_literal(&chars, i) {
            for j in i..end {
                if let Some(&literal) = chars.get(j) {
                    current.push(literal);
                }
            }
            i = end;
            continue;
        }
        match c {
            '(' | '[' | '{' | '<' => depth += 1,
            ')' | ']' | '}' | '>' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                if !current.trim().is_empty() {
                    out.push(std::mem::take(&mut current));
                }
                current.clear();
                i += 1;
                continue;
            }
            _ => {}
        }
        current.push(c);
        i += 1;
    }
    if !current.trim().is_empty() {
        out.push(current);
    }
    out
}

/// [`strip_cfg_test_items`], but blanking rather than deleting.
///
/// The gates that came before these two report a type name and let a reader
/// find it; `verify-serde` and `verify-repositories` report `file:line`, and a
/// stripper that *removes* a `#[cfg(test)] mod tests` from the middle of a
/// file renumbers every line after it. Same walk, same two primitives
/// ([`match_cfg_test`], [`end_of_cfg_test_item`]); only the output differs —
/// every removed character becomes a space, and every removed line break stays
/// a line break.
fn blank_cfg_test_items(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < chars.len() {
        if let Some(after_attr) = match_cfg_test(&chars, i) {
            let end = end_of_cfg_test_item(&chars, after_attr);
            for j in i..end {
                out.push(if chars.get(j) == Some(&'\n') {
                    '\n'
                } else {
                    ' '
                });
            }
            i = end;
            continue;
        }
        if let Some(c) = chars.get(i) {
            out.push(*c);
        }
        i += 1;
    }
    out
}

// ---------------------------------------------------------------------------
// verify-repositories
// ---------------------------------------------------------------------------

/// The crate that owns persistence. Standard 5 (ADR-0016) is a rule about
/// this directory's boundary, so the gate is written in terms of it rather
/// than in terms of a hard-coded list of type names.
const REPOSITORY_CRATE_DIR: &str = "backends/crates/vpay-db";

/// Field types that make a declaration an *implementation* rather than data.
///
/// This is the mechanical form of "owns a database handle". A row struct
/// (`ChargeRow`, `JobRow`) carries columns; an implementation carries the
/// connection it runs them on. Deriving the set this way rather than listing
/// `PgRepositories` and its siblings by name is what makes the gate cover a
/// type nobody has written yet: a new `SqlSomethingStore { pool: PgPool }` is
/// caught the day it is added, without anyone remembering to extend a
/// constant.
///
/// `sqlx` gives a handle two shapes — a pool or an open transaction — and
/// those were the whole list until 2026-09-06. **CrateStack gives it two
/// more**, and neither contains the word `PgPool`: `Cratestack` is the
/// generated runtime hub a store would hold instead of a pool
/// (`struct CsChargeStore { cs: Cratestack }` owns a connection and would
/// have been invisible here), and `SqlxRuntime` is the type it wraps, which
/// `cratestack-pg` re-exports and which a store could hold directly. Both are
/// added because the first signal is the only one that catches a helper an
/// umbrella delegates to — such a helper implements no `vpay-db` trait, so
/// the second signal cannot see it at all.
///
/// Matching is on identifier boundaries ([`word_lines`]), which is what keeps
/// `Cratestack` out of `CratestackError` and `CratestackContext` — both of
/// which appear in `vpay-db`'s `persistence` module, and neither of which is
/// a database handle. `a_cratestack_handle_is_a_handle_and_its_error_is_not`
/// asserts that rather than leaving it to the reader.
const DB_HANDLE_TYPES: [&str; 4] = ["PgPool", "Transaction", "Cratestack", "SqlxRuntime"];

/// The macro whose expansion `vpay-db` must never publish.
///
/// `include_server_schema!` expands to `pub mod cratestack_schema { … }` at
/// its invocation site: every model struct, every query delegate and a whole
/// generated `pub mod axum`. In a private module that is crate-internal
/// detail; at the crate root, or behind a `pub use`, it is public API of
/// `vpay-db` and a wholesale reversal of standard 5.
///
/// The check that follows is textual for a reason that is not laziness: the
/// module the macro creates **does not exist in any source file**, so the two
/// signals above — which read declarations and `impl` headers — cannot see
/// it, and neither can `cargo doc`'s intra-doc link resolution or any lint.
/// `pub use schema::cratestack_schema;` would hand `vpay_db::cratestack_schema::Charge`
/// to every consumer, and this gate said `ok` for it until this check landed.
const GENERATED_SCHEMA_MACRO: &str = "include_server_schema!";

/// Where a reach for a concrete implementation would be a defect: every
/// library crate that is not [`REPOSITORY_CRATE_DIR`], and both binaries.
const REPOSITORY_CONSUMER_DIRS: [&str; 2] = [LIBRARY_CRATES_DIR, "backends/apps"];

/// Fail if anything outside `vpay-db` names a concrete repository
/// implementation.
///
/// Standard 5 (ADR-0016): repositories are traits, their implementations are
/// private to `vpay-db`, and a handler or a service names the trait. The
/// compiler enforces the easy half — `pub(crate) struct PgRepositories` cannot
/// be named from another crate at all — and enforces nothing about the half
/// that actually happens, which is a type being made `pub` "just for this one
/// call site" and a `use` appearing in `vpay-api`. That is not a compile
/// error; it is a design decision reversed in a diff nobody reads as one.
///
/// # How the set of concrete types is established
///
/// Two signals, unioned, both derived from `vpay-db`'s own source rather than
/// listed here:
///
/// * a declaration whose body carries a [`DB_HANDLE_TYPES`] field — it owns a
///   connection, so it is an implementation and not data;
/// * a type on the right of `impl <T> for <U>` where `<T>` is a trait
///   `vpay-db` declares `pub` — it *is* one of the repositories, whatever it
///   holds.
///
/// The first catches a store over a foreign trait (`SqlClientAssertionStore`
/// implements `authkestra_op`'s `ClientAssertionStore`, which the second
/// signal cannot see). The second catches an implementation that reaches its
/// pool indirectly, which the first cannot. Neither alone is enough; both
/// were measured against this tree.
///
/// # Comments are stripped, unlike `verify-no-mocks`
///
/// `verify-no-mocks` matches `MockAdapter` in a comment on purpose: there is
/// no such code path, so a comment describing one is describing an intention.
/// Here the opposite holds — `PgRepositories` is a real type with a real
/// reason to be discussed, and an intra-doc link from `vpay-api` to
/// `vpay_db::…` is documentation rather than a reach. A `pub(crate)` type
/// cannot be linked to from another crate anyway, so rustdoc already fails
/// the case that would matter.
fn verify_repositories(root: &Path) -> Result<(), String> {
    let db_dir = root.join(REPOSITORY_CRATE_DIR);
    if !db_dir.is_dir() {
        return Err(format!(
            "{REPOSITORY_CRATE_DIR} is not a directory; this gate reads it to learn which types \
             are implementations, so a moved crate must fail rather than check nothing"
        ));
    }

    let db_files: Vec<(PathBuf, String)> = rust_sources(&db_dir)
        .into_iter()
        .filter(|path| path.components().any(|c| c.as_os_str() == "src"))
        .map(|path| {
            let text = fs::read_to_string(&path).unwrap_or_default();
            let scanned = blank_cfg_test_items(&strip_comments(&text));
            (path, scanned)
        })
        .collect();
    let db_sources: Vec<String> = db_files.iter().map(|(_, text)| text.clone()).collect();

    let concrete = concrete_repository_types(&db_sources);
    if concrete.is_empty() {
        return Err(format!(
            "{REPOSITORY_CRATE_DIR} declares no repository implementation this gate can see; \
             a check with nothing to look for passes by checking nothing"
        ));
    }

    let mut problems = generated_schema_leaks(root, &db_files);
    let mut scanned = 0usize;
    for dir in REPOSITORY_CONSUMER_DIRS {
        let Ok(entries) = fs::read_dir(root.join(dir)) else {
            return Err(format!("{dir}: not readable"));
        };
        let mut crate_dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir() && *path != db_dir)
            .collect();
        crate_dirs.sort();
        for crate_dir in crate_dirs {
            for path in rust_sources(&crate_dir) {
                if !path.components().any(|c| c.as_os_str() == "src") {
                    continue;
                }
                let text = fs::read_to_string(&path).unwrap_or_default();
                let searched = blank_cfg_test_items(&strip_comments(&text));
                scanned += 1;
                let file = relative(root, &path);
                for name in &concrete {
                    for line in word_lines(&searched, name) {
                        problems.push(format!(
                            "{file}:{line}: `{name}` is a concrete repository implementation in \
                             `vpay-db`; name the trait instead (ADR-0016, standard 5)"
                        ));
                    }
                }
            }
        }
    }

    if problems.is_empty() {
        println!(
            "verify-repositories: ok — {} concrete implementation(s) in {REPOSITORY_CRATE_DIR} \
             ({}), named by none of the {scanned} source file(s) outside it, and no generated \
             schema module is exported",
            concrete.len(),
            concrete
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(", "),
        );
        Ok(())
    } else {
        Err(format!(
            "repository-pattern violations:\n  - {}",
            problems.join("\n  - ")
        ))
    }
}

/// Every way `vpay-db` could be publishing a module that only exists after
/// macro expansion, reported as gate failures.
///
/// # Why a third check, and why it is textual
///
/// The two signals in [`concrete_repository_types`] read *declarations*. The
/// generated `cratestack_schema` module is declared by nothing: it appears
/// only in the token stream `include_server_schema!` produces, so a
/// `pub use schema::cratestack_schema;` in `lib.rs` publishes every model
/// struct, every query delegate and a whole generated `pub mod axum` as
/// `vpay_db::…` — and the gate, reading source text, saw a `pub use` naming
/// a module it had no opinion about and said `ok`. Measured on 2026-09-06,
/// on the branch that introduced the macro: both `pub mod schema;` and
/// `pub use schema::cratestack_schema;` cleared the gate as it stood.
///
/// # What it requires
///
/// For each file under `vpay-db/src` invoking [`GENERATED_SCHEMA_MACRO`]:
///
/// 1. it is not the crate root — a macro at `lib.rs` publishes its expansion
///    with no `pub` anywhere for a reader to notice;
/// 2. the module is declared in the crate root without an unrestricted `pub`
///    (`mod schema;` and `pub(crate) mod schema;` are both fine — neither is
///    reachable from another crate; `pub mod schema;` is not);
/// 3. it is declared *at all*, so a module the gate cannot find fails rather
///    than passing by finding nothing;
/// 4. no `pub use` anywhere in the crate names it;
/// 5. no unrestricted-`pub` *signature* anywhere in the crate names it.
///
/// `pub(crate)` is accepted rather than demanded because the rule is about
/// what leaves the crate, and a gate that insisted on the exact spelling
/// `mod schema;` would be a rule about characters.
///
/// # Why requirement 5, added 2026-09-06 by review
///
/// Requirements 2 and 4 read the two spellings that *name a module*. They are
/// not the only two ways out. Measured against the gate with 1–4 in place,
/// both of these compiled **and passed**:
///
/// ```text
/// pub type CratestackHandle = crate::schema::cratestack_schema::Cratestack;
/// pub fn cratestack_handle(pool: sqlx::PgPool)
///     -> crate::schema::cratestack_schema::Cratestack { … }
/// ```
///
/// Either one hands every consumer of `vpay-db` the generated runtime hub —
/// and through it every model delegate — which is the whole of what
/// requirements 2 and 4 exist to prevent, reached by a spelling they do not
/// read. `concrete_repository_types`' alias fixpoint does not catch them
/// either: it only promotes an alias whose *target* is already in the set,
/// and `Cratestack` is declared by no source file, so it never is.
///
/// So: any line naming the module whose enclosing item is introduced by an
/// unrestricted `pub` — `pub fn`, `pub type`, `pub const`, `pub static`,
/// `pub struct`, `pub enum`, `pub trait`, in any file of the crate — is a
/// violation. `mod` and `use` are excluded because 2 and 4 already own them
/// and say something more specific. `pub(crate)` and private items are not
/// violations, for requirement 2's reason: `PgRepositories`' own
/// `pub(crate) cs` field names the module on purpose and leaves no crate.
fn generated_schema_leaks(root: &Path, db_files: &[(PathBuf, String)]) -> Vec<String> {
    let mut problems = Vec::new();

    let generated: Vec<(&PathBuf, &String)> = db_files
        .iter()
        .filter(|(_, text)| text.contains(GENERATED_SCHEMA_MACRO))
        .map(|(path, text)| (path, text))
        .collect();
    if generated.is_empty() {
        return problems;
    }

    let root_text = db_files
        .iter()
        .find(|(path, _)| path.file_name().is_some_and(|name| name == "lib.rs"))
        .map(|(_, text)| text.as_str())
        .unwrap_or_default();

    for (path, _) in generated {
        let file = relative(root, path);
        let Some(module) = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .filter(|stem| *stem != "lib" && *stem != "mod")
        else {
            problems.push(format!(
                "{file}: `{GENERATED_SCHEMA_MACRO}` expands to `pub mod cratestack_schema` at \
                 its invocation site, so it must live in a named, private module — not in the \
                 crate root and not in a `mod.rs` (ADR-0016, standard 5)"
            ));
            continue;
        };

        let declaration = format!("mod {module};");
        let Some(at) = root_text.find(&declaration) else {
            problems.push(format!(
                "{file}: `lib.rs` declares no `mod {module};`, so this gate cannot tell whether \
                 the generated schema module is private; a check that cannot find its subject \
                 must fail rather than pass (ADR-0016, standard 5)"
            ));
            continue;
        };
        let before = root_text.get(..at).unwrap_or_default().trim_end();
        if before.ends_with("pub") {
            let line = before.matches('\n').count() + 1;
            problems.push(format!(
                "backends/crates/vpay-db/src/lib.rs:{line}: `pub mod {module};` publishes the \
                 module holding `{GENERATED_SCHEMA_MACRO}`, and with it every generated model, \
                 delegate and the generated `axum` surface, as `vpay_db::{module}::…`. Declare \
                 it `mod {module};` (ADR-0016, standard 5)"
            ));
        }

        for (source_path, text) in db_files {
            for line in exported_use_lines_naming(text, module) {
                problems.push(format!(
                    "{}:{line}: a `pub use` naming `{module}` re-exports the expansion of \
                     `{GENERATED_SCHEMA_MACRO}` out of `vpay-db`. The generated module does not \
                     exist in any source file, so nothing else in this repository would object \
                     (ADR-0016, standard 5)",
                    relative(root, source_path),
                ));
            }
            for line in exported_signature_lines_naming(text, module) {
                problems.push(format!(
                    "{}:{line}: an unrestricted `pub` item names `{module}`, so the expansion of \
                     `{GENERATED_SCHEMA_MACRO}` leaves `vpay-db` through its signature — a \
                     `pub type` alias or a `pub fn` returning the generated runtime hands out \
                     every model delegate just as surely as a `pub use` does, and neither names \
                     a type any source file declares. Make it `pub(crate)` (ADR-0016, \
                     standard 5)",
                    relative(root, source_path),
                ));
            }
        }
    }

    problems.sort();
    problems.dedup();
    problems
}

/// The item keywords that introduce something a crate can hand out, minus the
/// two [`generated_schema_leaks`] already reports more specifically.
///
/// `mod` and `use` are absent on purpose: requirements 2 and 4 own them and
/// their messages say what to do about them, so including them here would
/// report one mistake twice and in the vaguer of the two wordings.
const EXPORTABLE_ITEM_KEYWORDS: [&str; 10] = [
    "fn ",
    "async fn ",
    "unsafe fn ",
    "const fn ",
    "type ",
    "const ",
    "static ",
    "struct ",
    "enum ",
    "trait ",
];

/// Every line whose enclosing item is introduced by an unrestricted `pub` and
/// which names `module` as a whole word.
///
/// # Why line-anchored rather than parsed
///
/// The gate reads source text (`generated_schema_leaks` says why), so the
/// question "is this occurrence part of a public signature or part of a
/// function body?" has to be answered without a syntax tree. Walking back to
/// the nearest line that *starts* an item or a statement answers it well
/// enough to be worth having, and errs in the safe direction:
///
/// - `pub type X = crate::schema::…;` — the naming line is its own anchor and
///   starts `pub type` → reported.
/// - `pub fn f(\n    a: A,\n) -> crate::schema::… {` — the naming line
///   anchors back to `pub fn f(` → reported.
/// - `pub(crate) cs: crate::schema::…,` — anchors to itself, `pub(crate)` is
///   not `pub ` → not reported, which is `PgRepositories`' real field.
/// - `let cs = crate::schema::…::builder(pool).build();` — anchors to itself,
///   starts `let` → not reported, which is `PgRepositories::boxed`'s body.
///
/// A `pub fn` on an inherent impl of a `pub(crate)` type would be reported
/// even though nothing outside the crate can call it. That is deliberate: a
/// gate about what leaves a crate should over-report a `pub` that means
/// nothing rather than under-report one that means everything, and the fix is
/// to write the visibility that was intended.
fn exported_signature_lines_naming(text: &str, module: &str) -> Vec<usize> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();

    for (index, line) in lines.iter().enumerate() {
        if word_lines(line, module).is_empty() {
            continue;
        }
        let anchor = (0..=index).rev().find_map(|i| {
            let candidate = lines.get(i).copied().unwrap_or_default().trim_start();
            starts_an_item_or_statement(candidate).then_some((i, candidate))
        });
        let Some((anchor_index, anchor)) = anchor else {
            continue;
        };
        let Some(rest) = anchor.strip_prefix("pub ") else {
            continue;
        };
        if EXPORTABLE_ITEM_KEYWORDS
            .iter()
            .any(|keyword| rest.starts_with(keyword))
        {
            // The *item's* line, not the naming line: a `pub fn` that mentions
            // the module in both its return type and its body is one leak, and
            // the line worth printing is the one whose visibility is wrong.
            out.push(anchor_index + 1);
        }
    }

    out.dedup();
    out
}

/// Whether a trimmed line begins a Rust item or statement rather than
/// continuing one.
///
/// The anchor set for [`exported_signature_lines_naming`]. `}` is in it
/// because a closing brace ends whatever came before, so a line after one
/// that is not itself an item start belongs to no signature.
fn starts_an_item_or_statement(line: &str) -> bool {
    const STARTERS: [&str; 16] = [
        "pub ", "pub(", "fn ", "async ", "unsafe ", "type ", "const ", "static ", "struct ",
        "enum ", "trait ", "impl ", "mod ", "use ", "let ", "}",
    ];
    STARTERS.iter().any(|starter| line.starts_with(starter))
}

/// Line numbers of every `pub use` whose tree names `module` as a path
/// segment.
///
/// Whole-segment matching, so `pub use schema_helpers::…` is not a hit on
/// `schema`; and only `pub` forms, because a private `use` is not a route out
/// of the crate — the same rule [`exported_aliases`] applies.
fn exported_use_lines_naming(text: &str, module: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, m) in text.match_indices("pub use ") {
        if text
            .get(..i)
            .and_then(|before| before.chars().next_back())
            .is_some_and(is_ident_char)
        {
            continue;
        }
        let rest = text.get(i + m.len()..).unwrap_or_default();
        let tree = rest
            .get(..rest.find(';').unwrap_or(rest.len()))
            .unwrap_or_default();
        if !word_lines(tree, module).is_empty() {
            out.push(text.get(..i).unwrap_or_default().matches('\n').count() + 1);
        }
    }
    out
}

/// The concrete repository implementations declared by `vpay-db`'s sources.
///
/// Takes the already-scanned texts rather than reading the tree, so the two
/// signals can be driven over a synthetic crate — including one this
/// repository does not have (an implementation that holds no pool of its own).
///
/// # The third signal: a name `vpay-db` hands out for one of the first two
///
/// The two signals above find a *declaration*. Neither finds the other way a
/// consumer can end up holding a concrete implementation, which is for
/// `vpay-db` itself to publish a second name for one:
///
/// ```text
/// pub use repository::PgRepositories as Repos;   // vpay-db
/// pub type Repos = crate::repository::PgRepositories;
/// use vpay_db::Repos;                            // vpay-api — same type
/// ```
///
/// Measured on 2026-09-05, on the branch that introduced this gate: both
/// spellings passed it. The gate matches names textually (`word_lines`), so a
/// type that reaches a consumer under a different word is invisible to it, and
/// "make it `pub(crate)` and re-export it under a friendlier name" is a
/// plausible thing for someone to do *without* believing they are reversing
/// ADR-0016 standard 5 — which is exactly the failure mode this gate exists
/// for, since the compiler has no opinion either.
///
/// So an alias `vpay-db` declares for a type already in the set joins the set.
/// Iterated to a fixpoint, because an alias of an alias is still a name for
/// the same implementation. Nothing in `vpay-db` declares one today — the only
/// `pub type` it has is `TxFuture`, whose right-hand side is a
/// `Pin<Box<dyn Future>>` and therefore in nobody's set — so this signal adds
/// no name to the current tree and is here for the day it would.
fn concrete_repository_types(sources: &[String]) -> BTreeSet<String> {
    let mut traits = BTreeSet::new();
    for text in sources {
        traits.extend(public_traits(text));
    }

    let mut out = BTreeSet::new();
    for text in sources {
        for declaration in declarations(text) {
            if declaration.body.is_some_and(|body| {
                DB_HANDLE_TYPES
                    .iter()
                    .any(|ty| !word_lines(body, ty).is_empty())
            }) {
                out.insert(declaration.name.clone());
            }
        }
        for (trait_name, type_name) in trait_impls(text) {
            if traits.contains(&trait_name) {
                out.insert(type_name);
            }
        }
    }

    let aliases: Vec<(String, String)> = sources.iter().flat_map(|t| exported_aliases(t)).collect();
    // A fixpoint rather than one pass: `pub type A = PgRepositories; pub type
    // B = A;` is two hops, and a bound of `aliases.len()` iterations is enough
    // for any chain a file can spell without cycling.
    for _ in 0..=aliases.len() {
        let mut grew = false;
        for (alias, target) in &aliases {
            if out.contains(target) && out.insert(alias.clone()) {
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    out
}

/// Every `(alias, target)` a crate publishes: `pub use path::Target as Alias`
/// and `pub type Alias = path::Target`.
///
/// `target` is reduced to its final path segment, matching the set
/// [`concrete_repository_types`] compares it against; generic arguments are
/// dropped by [`final_segment`], so `pub type Rows = Vec<ChargeRow>` yields
/// `Vec` and matches nothing, which is the intended answer — a container of a
/// row is not a repository implementation.
///
/// Only `pub` forms are read. A private alias cannot be named from another
/// crate, so it is not a route out of `vpay-db`.
fn exported_aliases(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();

    for (i, m) in text.match_indices("pub use ") {
        if text
            .get(..i)
            .and_then(|before| before.chars().next_back())
            .is_some_and(is_ident_char)
        {
            continue;
        }
        let rest = text.get(i + m.len()..).unwrap_or_default();
        let tree = rest
            .get(..rest.find(';').unwrap_or(rest.len()))
            .unwrap_or_default();
        // A use tree is a nest of `{}` groups; splitting on the delimiters
        // gives one atom per imported path, and only an atom carrying ` as `
        // introduces a name that is not already the type's own.
        for atom in tree.split(['{', '}', ',']) {
            let Some((target, alias)) = atom.split_once(" as ") else {
                continue;
            };
            let alias: String = alias
                .trim_start()
                .chars()
                .take_while(|c| is_ident_char(*c))
                .collect();
            let target = final_segment(target);
            if !alias.is_empty() && !target.is_empty() {
                out.push((alias, target));
            }
        }
    }

    for (i, m) in text.match_indices("pub type ") {
        if text
            .get(..i)
            .and_then(|before| before.chars().next_back())
            .is_some_and(is_ident_char)
        {
            continue;
        }
        let rest = text.get(i + m.len()..).unwrap_or_default();
        let alias: String = rest.chars().take_while(|c| is_ident_char(*c)).collect();
        let statement = rest
            .get(..rest.find(';').unwrap_or(rest.len()))
            .unwrap_or_default();
        // The `=` at depth zero, not the first one: `pub type F<T = Bar> = Baz`
        // puts a defaulted type parameter's `=` before the assignment's, and
        // splitting on that would read the alias's own default as its target.
        let Some(right) = assignment_right_hand_side(statement) else {
            continue;
        };
        let target = final_segment(right);
        if !alias.is_empty() && !target.is_empty() {
            out.push((alias, target));
        }
    }

    out
}

/// Every trait a crate declares `pub`.
fn public_traits(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, m) in text.match_indices("pub trait ") {
        if text
            .get(..i)
            .and_then(|before| before.chars().next_back())
            .is_some_and(is_ident_char)
        {
            continue;
        }
        let name: String = text
            .get(i + m.len()..)
            .unwrap_or_default()
            .chars()
            .take_while(|c| is_ident_char(*c))
            .collect();
        if !name.is_empty() {
            out.push(name);
        }
    }
    out
}

/// Every `impl <trait> for <type>` in `text`, as `(trait, type)`, each
/// reduced to its final path segment with any generic arguments dropped.
///
/// `impl PaymentIntents for crate::repository::PgRepositories` yields
/// `("PaymentIntents", "PgRepositories")`: the gate is about which *type* is
/// being implemented for, and the path it is spelled through is the author's
/// choice rather than part of the rule.
fn trait_impls(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (i, m) in text.match_indices("impl") {
        if text
            .get(..i)
            .and_then(|before| before.chars().next_back())
            .is_some_and(is_ident_char)
        {
            continue;
        }
        let Some(rest) = text.get(i + m.len()..) else {
            continue;
        };
        if rest.chars().next().is_some_and(is_ident_char) {
            continue;
        }
        let header = rest
            .get(..rest.find(['{', ';']).unwrap_or(rest.len()))
            .unwrap_or_default();
        let (parameters, header) = strip_impl_generics(header);
        let Some((subject, target)) = split_impl_header(header) else {
            continue;
        };
        let target = final_segment(&target);
        // A blanket impl's target is the impl's own type *parameter*, not a
        // type: `impl<S: TransactionSource + ?Sized> UnitOfWork for S` gives
        // every transaction source a `transaction` method and declares no
        // implementation of its own. Counting `S` would have put a
        // one-character "concrete type" in the set, and `S` occurs in a
        // generic bound in half of `vpay-api` — the gate would have failed 37
        // times on the workspace it is meant to pass on. Measured, not
        // imagined: that is exactly what it did before this line existed.
        if parameters.contains(&target) {
            continue;
        }
        out.push((final_segment(&subject), target));
    }
    out
}

/// An `impl` header's own generic parameter names, and the rest of the header.
///
/// Both halves earn their keep. `impl<'a> Jobs<'a> for Pg<'a>` names the trait
/// `Jobs`, and a scan that read the header from the first character would read
/// the trait as `<'a> Jobs<'a>` and reduce it to nothing — a *silent* miss,
/// the direction this file's module docs warn about, because a trait that
/// reduces to the empty string matches no declared trait and the impl is
/// simply never seen. The parameter *names* matter for the opposite reason:
/// they are what tells a blanket impl from a real one.
///
/// Lifetimes are dropped (no impl targets one) and `const N: usize` yields
/// `N`, because a const parameter is as un-concrete a target as a type
/// parameter.
fn strip_impl_generics(header: &str) -> (Vec<String>, &str) {
    let trimmed = header.trim_start();
    if !trimmed.starts_with('<') {
        return (Vec::new(), trimmed);
    }
    let mut depth = 0usize;
    for (i, c) in trimmed.char_indices() {
        match c {
            '<' => depth += 1,
            '>' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let inside = trimmed.get(1..i).unwrap_or_default();
                    let rest = trimmed.get(i + c.len_utf8()..).unwrap_or_default();
                    return (generic_parameter_names(inside), rest);
                }
            }
            _ => {}
        }
    }
    (Vec::new(), trimmed)
}

/// The names declared by a generic parameter list's interior.
fn generic_parameter_names(inside: &str) -> Vec<String> {
    top_level_members(inside)
        .iter()
        .filter_map(|parameter| {
            let parameter = parameter.trim();
            let parameter = parameter.strip_prefix("const ").unwrap_or(parameter);
            let name: String = parameter
                .trim_start()
                .chars()
                .take_while(|c| is_ident_char(*c))
                .collect();
            (!name.is_empty()).then_some(name)
        })
        .collect()
}

/// An `impl` header split at its `for`, or `None` for an inherent `impl`.
///
/// Depth is tracked so a higher-ranked bound (`for<'a>`) inside the generics
/// is not mistaken for the keyword that separates a trait from its type.
fn split_impl_header(header: &str) -> Option<(String, String)> {
    let chars: Vec<char> = header.chars().collect();
    let mut depth = 0usize;
    let mut i = 0usize;
    while i < chars.len() {
        match chars.get(i) {
            Some('<' | '(' | '[') => depth += 1,
            Some('>' | ')' | ']') => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0
            && chars.get(i) == Some(&'f')
            && chars.get(i + 1) == Some(&'o')
            && chars.get(i + 2) == Some(&'r')
            && !chars.get(i.wrapping_sub(1)).copied().is_some_and(is_ident_char)
            && !chars.get(i + 3).copied().is_some_and(is_ident_char)
            // `for<'a>` opens a bound, not a target.
            && chars.get(i + 3) != Some(&'<')
        {
            let subject: String = chars.get(..i)?.iter().collect();
            let target: String = chars.get(i + 3..)?.iter().collect();
            return Some((subject.trim().to_owned(), target.trim().to_owned()));
        }
        i += 1;
    }
    None
}

/// The final `::` segment of a path, with generic arguments and `where`
/// noise removed — `crate::repository::PgRepositories` is `PgRepositories`.
fn final_segment(path: &str) -> String {
    let trimmed = path.trim();
    let head = trimmed
        .get(..trimmed.find(['<', ' ']).unwrap_or(trimmed.len()))
        .unwrap_or_default();
    head.rsplit("::").next().unwrap_or(head).trim().to_owned()
}

/// What a `pub type` statement assigns: everything after its `=` at depth
/// zero, or `None` if it has none.
///
/// `<>` depth is tracked for [`declaration_shape`]'s reason — a generic
/// parameter list is crossed rather than read — and `=` is the character that
/// appears inside one, as a parameter default or an associated-type binding.
fn assignment_right_hand_side(statement: &str) -> Option<&str> {
    let mut depth = 0usize;
    for (i, c) in statement.char_indices() {
        match c {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth = depth.saturating_sub(1),
            '=' if depth == 0 => return statement.get(i + c.len_utf8()..),
            _ => {}
        }
    }
    None
}

/// The 1-based lines on which `word` appears in `text` as a whole identifier.
///
/// Whole-word, so `PgRepositoriesBuilder` is not a reach for `PgRepositories`
/// — the same guard [`has_classify_impl`] applies for the same reason: a
/// longer name is a different type.
fn word_lines(text: &str, word: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, m) in text.match_indices(word) {
        if text
            .get(..i)
            .and_then(|before| before.chars().next_back())
            .is_some_and(is_ident_char)
        {
            continue;
        }
        if text
            .get(i + m.len()..)
            .and_then(|after| after.chars().next())
            .is_some_and(is_ident_char)
        {
            continue;
        }
        out.push(text.get(..i).unwrap_or_default().matches('\n').count() + 1);
    }
    out
}

// ---------------------------------------------------------------------------
// verify-sdk-parity
// ---------------------------------------------------------------------------

/// The matrix this check reads.
///
/// [ADR-0015](../../docs/adr/0015-sdk-parity.md): the two merchant SDKs must
/// offer the same capabilities with the same wire semantics, the matrix is
/// the record of where they do, and this function is the enforcement. Modelled
/// on [`verify_status`] — a machine check over a markdown table, so the
/// document a human reads is the document the build checks.
///
/// The folder of data files this check reads: every `.md` file in it, in file
/// name order. [`SDK_PARITY_DOC`] is only the index that links them.
///
/// One file per slice of a table keeps each page short. The check reads them
/// all, so a table in any file counts and a file nobody reads cannot exist.
const SDK_PARITY_DIR: &str = "schemas/sdk-parity";

/// The index page of the data folder, and the file name tests give a synthetic matrix.
#[cfg(test)]
const SDK_PARITY_DOC: &str = "schemas/sdk-parity.md";

/// Every `.md` file directly in `root/dir`, sorted by name, as
/// `(repo-relative path, text)`. An empty or missing folder is an error: a
/// reader of a data folder that found nothing would pass by checking nothing.
fn read_data_folder(root: &Path, dir: &str) -> Result<Vec<(String, String)>, String> {
    let entries = fs::read_dir(root.join(dir))
        .map_err(|e| format!("{dir}: {e} (the data folder is mandatory — a gate reads it)"))?;
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| {
            Path::new(name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        })
        .collect();
    names.sort();
    if names.is_empty() {
        return Err(format!("{dir} holds no Markdown file for the gate to read"));
    }
    names
        .into_iter()
        .map(|name| {
            let path = format!("{dir}/{name}");
            fs::read_to_string(root.join(&path))
                .map(|text| (path.clone(), text))
                .map_err(|e| format!("{path}: {e}"))
        })
        .collect()
}

/// The first header cell that marks a table as one of the parity matrices.
///
/// A marker rather than "every table in the file", for the same reason
/// [`STATUS_TOKEN_HEADING`] names a section: the document also carries a gap
/// ledger and a legend, and a check that tried to read those as matrices
/// would either fail on prose or force the prose out of the document.
const PARITY_TABLE_MARKER: &str = "Capability";

/// Directories that hold no first-party source and would only slow the walk
/// down — or, worse, contribute a test name from a vendored dependency and
/// let a ✅ cell be satisfied by somebody else's test.
///
/// `.dart_tool` and `build` joined the list for the Flutter plugin
/// (2026-09-13): both hold generated or vendored Dart, and left unskipped
/// either would let a package's own tooling — or a dependency pulled in by
/// `pub get` — satisfy a ✅ cell nobody wrote.
const PARITY_SKIPPED_DIRS: [&str; 7] = [
    "node_modules",
    "dist",
    "target",
    ".git",
    "coverage",
    ".dart_tool",
    "build",
];

/// Extensions [`test_names_in`] knows how to read.
const PARITY_TS_EXTENSIONS: [&str; 5] = ["ts", "tsx", "mts", "mjs", "js"];

/// One parity table: the SDK trees its columns compare, and its rows.
struct ParityTable {
    /// Repo-relative path of the file the table is in.
    file: String,
    /// Repo-relative SDK roots, one per column after `Capability`.
    columns: Vec<String>,
    rows: Vec<ParityRow>,
    /// 1-based line number of the header row, for failure messages.
    line: usize,
}

/// One capability row: what is being compared, and one cell per column.
struct ParityRow {
    /// Repo-relative path of the file the row is in.
    file: String,
    capability: String,
    cells: Vec<String>,
    /// 1-based line number, so a failure can be pasted into an editor.
    line: usize,
}

/// Fail if the parity matrix and the SDK trees disagree, in either direction.
///
/// Six rules, one per way the matrix could start lying:
///
/// * a `✅` cell on a row that names a `<resource>.<method>` may only appear
///   in a column whose **own tree declares that method**. Until 2026-09-08
///   nothing asked: deleting `invoices.void` from `sdks/rust` alone was
///   measured to exit 0, because the doc→code direction below was satisfied
///   by `sdks/nodejs` still declaring it and the cell's named test went on
///   existing as the *other* SDK's source text. A ✅ is a claim about one
///   SDK, and telling the two apart is the only thing the row's two cells
///   are for.
/// * a `✅` cell names the test(s) that prove the capability **in that SDK**,
///   and every one of them must exist there — a Rust `#[test]`/`#[tokio::test]`
///   function, a TypeScript `it("…")`/`test("…")`, or (2026-09-13) a Dart
///   `test('…')`/`testWidgets('…')`/`group('…')` with that exact name, and
///   not carrying `skip: true` or a string `skip:` reason. Renaming a test
///   without updating the matrix is the ordinary way a proof-of-parity claim
///   rots, and it fails here instead.
/// * a `⛔` cell must carry a date. ADR-0015 allows a capability to be
///   missing from one SDK; it does not allow the absence to be undated,
///   because an undated gap is indistinguishable from one nobody has looked
///   at since it was written.
/// * no cell may be blank. A blank cell is the only answer that says nothing,
///   and it is what an unfinished row looks like.
/// * **code → doc**: every `<resource>.<method>` an SDK declares has a row.
/// * **doc → code**: every `<resource>.<method>` row names a method at least
///   one SDK declares, unless the row is a dated `⛔` in every column.
///
/// The two directional rules landed on 2026-09-06 and are the reason this gate is worth
/// anything as a *parity* check. Until then it read the matrix and only ever
/// asked whether what the matrix said was true; deleting a whole row was
/// measured to pass (350 proving tests → 347, exit 0), and a method with no
/// row at all was invisible. ADR-0015's rule is "every SDK ships every
/// feature or a dated gap", which is a claim about the SDKs, and a check that
/// starts from the document can only ever verify the document's own
/// footnotes. See `docs/plans/exp15-notes/C.md`.
fn verify_sdk_parity(root: &Path) -> Result<(), String> {
    let files = read_data_folder(root, SDK_PARITY_DIR)
        .map_err(|e| format!("{e} (the parity matrix is mandatory — see ADR-0015)"))?;

    let outcome = parity_outcome_in(root, &files);
    if !outcome.problems.is_empty() {
        return Err(format!(
            "sdk parity violations:\n  - {}",
            outcome.problems.join("\n  - ")
        ));
    }

    println!(
        "verify-sdk-parity: ok — {} proving test(s) named in {} file(s) of {SDK_PARITY_DIR} all exist, \
         {} dated gap(s), {} SDK method(s) enumerated across {} row(s)",
        outcome.proven,
        files.len(),
        outcome.gaps,
        outcome.methods,
        outcome.capability_rows
    );
    Ok(())
}

/// What [`parity_outcome`] found: everything wrong, and the counts the
/// success line reports.
struct ParityOutcome {
    problems: Vec<String>,
    proven: usize,
    gaps: usize,
    /// Distinct `<resource>.<method>` capabilities enumerated from the SDK
    /// trees. Reported because a gate that silently enumerated nothing would
    /// pass both new directions vacuously, and the number is the cheapest
    /// thing that would make that visible.
    methods: usize,
    /// Rows whose capability cell names a `<resource>.<method>`.
    capability_rows: usize,
}

/// Checks every cell of every parity table in `doc` against the SDK trees
/// under `root`, and the two trees against each other's record of them.
///
/// Takes the document text rather than reading it, so the rules can be proven
/// against synthetic matrices — including matrices this repository does not
/// have and must never grow (a `✅` naming a test that was renamed away, a
/// blank cell, an undated `⛔`, a deleted row, a row for a method nothing
/// ships).
#[cfg(test)]
fn parity_outcome(root: &Path, doc: &str) -> ParityOutcome {
    parity_outcome_in(root, &[(SDK_PARITY_DOC.to_owned(), doc.to_owned())])
}

/// [`parity_outcome`] over several files: every table in every file is read,
/// and a message names the file and line it is about.
fn parity_outcome_in(root: &Path, files: &[(String, String)]) -> ParityOutcome {
    let mut problems = Vec::new();
    let mut proven = 0usize;
    let mut gaps = 0usize;

    let tables: Vec<ParityTable> = files
        .iter()
        .flat_map(|(file, doc)| parity_tables(file, doc))
        .collect();
    if tables.is_empty() {
        problems.push(format!(
            "{SDK_PARITY_DIR} carries no table whose first column is `{PARITY_TABLE_MARKER}`; \
             the matrix is the record and this check reads it, so a document without one \
             would pass by checking nothing"
        ));
        return ParityOutcome {
            problems,
            proven,
            gaps,
            methods: 0,
            capability_rows: 0,
        };
    }

    // One enumeration per distinct column, not per table: every table in the
    // document compares the same two SDK roots, and walking each of them once
    // per table would be five identical walks.
    let mut shipped: BTreeMap<String, SdkMethod> = BTreeMap::new();
    let mut declared_by: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut spellings_used: BTreeSet<usize> = BTreeSet::new();
    let mut walked: BTreeSet<&str> = BTreeSet::new();
    let mut named_by_a_row: BTreeSet<String> = BTreeSet::new();
    let mut capability_rows = 0usize;

    for table in &tables {
        let mut indexes = Vec::new();
        for column in &table.columns {
            let dir = root.join(column);
            if !dir.is_dir() {
                problems.push(format!(
                    "{}:{}: column `{column}` is not a directory in this repository",
                    table.file, table.line
                ));
            }
            if walked.insert(column.as_str()) {
                let mut declared = BTreeSet::new();
                for mut method in sdk_methods(root, column) {
                    if let Some((at, canonical)) = canonical_capability(column, &method.capability)
                    {
                        spellings_used.insert(at);
                        method.capability = canonical.to_owned();
                    }
                    declared.insert(method.capability.clone());
                    // First declaration wins, so the reported `file:line` is
                    // stable rather than dependent on column order.
                    shipped.entry(method.capability.clone()).or_insert(method);
                }
                declared_by.insert(column.clone(), declared);
            }
            indexes.push(test_names_in(&dir));
        }

        for row in &table.rows {
            if row.cells.len() != table.columns.len() {
                problems.push(format!(
                    "{}:{}: row `{}` has {} cell(s), the table has {} column(s)",
                    row.file,
                    row.line,
                    row.capability,
                    row.cells.len(),
                    table.columns.len()
                ));
                continue;
            }
            let capability = row_capability(&row.capability);
            if let Some(capability) = capability.as_deref() {
                capability_rows += 1;
                check_row_names_a_shipped_method(capability, row, &shipped, &mut problems);
                named_by_a_row.insert(capability.to_owned());
            }
            // The per-column rule asks *which* SDK ships it, so it has nothing
            // to add about a capability NO SDK ships — that is one defect, and
            // `check_row_names_a_shipped_method` has already named it once.
            let capability = capability.filter(|c| shipped.contains_key(c));
            for ((cell, column), index) in row.cells.iter().zip(&table.columns).zip(&indexes) {
                check_parity_cell(
                    cell,
                    column,
                    index,
                    row,
                    capability.as_deref(),
                    declared_by.get(column),
                    &mut problems,
                    &mut proven,
                    &mut gaps,
                );
            }
        }
    }

    for (capability, method) in &shipped {
        if !named_by_a_row.contains(capability) {
            problems.push(format!(
                "{}:{}: `{capability}` is shipped and has no row in {SDK_PARITY_DIR} — \
                 ADR-0015 records every capability, so a method the matrix never mentions is \
                 one it can never notice a divergence in. Add a row naming the test(s) that \
                 prove it in each SDK, or a dated ⛔ row if it is untested; never a row \
                 inventing a test name",
                method.file, method.line
            ));
        }
    }

    // The spelling table, checked in the direction that lets it rot: an entry
    // nothing declares is an exemption that has outlived the divergence it was
    // written for, and it would go on quietly widening what a ✅ cell accepts.
    // `verify-serde`'s exemption table is read both ways for the same reason.
    for (at, (column, declared_as, canonical)) in PARITY_COLUMN_SPELLINGS.iter().enumerate() {
        // Scoped to the columns this document compares and the rows it
        // carries, so the rule is about *this* matrix: a synthetic one that
        // never mentions the capability is not a tree where the entry has
        // gone stale, it is a tree the entry does not speak about.
        if spellings_used.contains(&at)
            || !walked.contains(column)
            || !named_by_a_row.contains(*canonical)
        {
            continue;
        }
        problems.push(format!(
            "PARITY_COLUMN_SPELLINGS[{at}]: `{column}` declares no `{declared_as}`, so the entry \
             mapping it onto the row `{canonical}` exempts nothing. Delete the entry — a stale \
             spelling exemption goes on accepting a ✅ cell for a method that column stopped \
             declaring"
        ));
    }

    ParityOutcome {
        problems,
        proven,
        gaps,
        methods: shipped.len(),
        capability_rows,
    }
}

/// The doc → code direction, applied to one capability row.
fn check_row_names_a_shipped_method(
    capability: &str,
    row: &ParityRow,
    shipped: &BTreeMap<String, SdkMethod>,
    problems: &mut Vec<String>,
) {
    if shipped.contains_key(capability) || is_planned_gap_row(row) {
        return;
    }
    problems.push(format!(
        "{}:{}: row `{capability}` names a method no SDK declares — a row for a \
         capability nothing ships is a claim the matrix keeps making after the code stopped \
         backing it. Delete the row, or record it as a dated ⛔ in every column if it is \
         planned rather than gone",
        row.file, row.line
    ));
}

/// The first three rules on [`verify_sdk_parity`], plus the per-column rule,
/// applied to one cell.
///
/// `capability` is the `<resource>.<method>` this row names, if it names one,
/// and `declared` is the set of capabilities **this column's own tree**
/// declares — the pair that makes a `✅` a claim about this SDK rather than
/// about either of them.
#[expect(
    clippy::too_many_arguments,
    reason = "seven inputs and two counters; splitting them into a struct would name the \
              same fields once more without changing what the function decides"
)]
fn check_parity_cell(
    cell: &str,
    column: &str,
    index: &BTreeSet<String>,
    row: &ParityRow,
    capability: Option<&str>,
    declared: Option<&BTreeSet<String>>,
    problems: &mut Vec<String>,
    proven: &mut usize,
    gaps: &mut usize,
) {
    let text = cell.trim();
    let at = format!("{}:{} `{}` / {column}", row.file, row.line, row.capability);

    if text.is_empty() {
        problems.push(format!(
            "{at}: the cell is blank — every capability is answered ✅ (naming the test(s) \
             that prove it) or ⛔ (with a dated gap line)"
        ));
        return;
    }

    if text.starts_with('✅') {
        // The per-column rule, checked BEFORE the test names: a ✅ says *this*
        // SDK ships the capability, and until 2026-09-08 nothing here asked
        // that column whether it did. Deleting `void` from `sdks/rust` alone
        // was measured to exit 0 — the doc→code direction was satisfied by
        // `sdks/nodejs` still declaring it, and the cell's named test is
        // source text that goes on existing because it is the *other* SDK's.
        // See `docs/plans/exp33-sdk-invoices-notes/opus-review.md`.
        if let (Some(capability), Some(declared)) = (capability, declared)
            && !declared.contains(capability)
        {
            problems.push(format!(
                "{at}: ✅ claims `{capability}`, which `{column}` does not declare — a ✅ is a \
                 claim about THIS SDK, and the other column declaring it is what the row's two \
                 cells exist to tell apart. Ship the method here, or make this cell a dated ⛔"
            ));
            return;
        }
        let names = code_spans(text);
        if names.is_empty() {
            problems.push(format!(
                "{at}: ✅ names no test — a ✅ cell lists the test(s) that prove it, each in \
                 backticks"
            ));
            return;
        }
        for name in names {
            if index.contains(&name) {
                *proven += 1;
            } else {
                problems.push(format!(
                    "{at}: names the test `{name}`, which does not exist under `{column}` \
                     (looked for a Rust `#[test]`/`#[tokio::test]` fn, a TypeScript \
                     `it(\"…\")`/`test(\"…\")`, or a Dart `test('…')`/`testWidgets('…')`/ \
                     `group('…')` with exactly that name, ignoring anything `#[ignore]`d or \
                     `skip:`ped)"
                ));
            }
        }
        return;
    }

    if text.starts_with('⛔') {
        if contains_iso_date(text) {
            *gaps += 1;
        } else {
            problems.push(format!(
                "{at}: ⛔ with no date — a gap is recorded with the date it was found \
                 (YYYY-MM-DD), the reason, and who owns closing it"
            ));
        }
        return;
    }

    problems.push(format!(
        "{at}: the cell must begin with ✅ or ⛔, and begins `{}`",
        text.chars().take(16).collect::<String>()
    ));
}

/// Every table in `doc` whose first header cell is [`PARITY_TABLE_MARKER`].
///
/// The remaining header cells are the SDK roots the table compares, written
/// as code spans (`` `sdks/rust` ``) so the document reads as paths and the
/// check can take them literally.
fn parity_tables(file: &str, doc: &str) -> Vec<ParityTable> {
    let lines: Vec<&str> = doc.lines().collect();
    let mut out = Vec::new();
    let mut i = 0usize;

    while i < lines.len() {
        let Some(header) = lines.get(i).and_then(|l| table_row(l)) else {
            i += 1;
            continue;
        };
        if header.first().map(String::as_str) != Some(PARITY_TABLE_MARKER) || header.len() < 2 {
            i += 1;
            continue;
        }
        let separator = lines.get(i + 1).and_then(|l| table_row(l));
        let Some(separator) = separator else {
            i += 1;
            continue;
        };
        if separator.len() != header.len() || !separator.iter().all(|c| is_separator_cell(c)) {
            i += 1;
            continue;
        }

        let columns: Vec<String> = header
            .iter()
            .skip(1)
            .map(|cell| {
                code_spans(cell)
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| cell.clone())
            })
            .collect();

        let header_line = i + 1;
        let mut rows = Vec::new();
        let mut j = i + 2;
        while let Some(cells) = lines.get(j).and_then(|l| table_row(l)) {
            let capability = cells.first().cloned().unwrap_or_default();
            rows.push(ParityRow {
                file: file.to_owned(),
                capability,
                cells: cells.into_iter().skip(1).collect(),
                line: j + 1,
            });
            j += 1;
        }

        out.push(ParityTable {
            file: file.to_owned(),
            columns,
            rows,
            line: header_line,
        });
        i = j;
    }

    out
}

/// The cells of a markdown table row, or `None` if the line is not one.
///
/// A cell may not contain a `|`; the matrix has no need for one and
/// supporting `\|` would mean a second escaping rule that only this check
/// understands.
fn table_row(line: &str) -> Option<Vec<String>> {
    let trimmed = line.trim();
    if !trimmed.starts_with('|') || !trimmed.ends_with('|') || trimmed.len() < 2 {
        return None;
    }
    let inner = trimmed.strip_prefix('|')?.strip_suffix('|')?;
    Some(
        inner
            .split('|')
            .map(|cell| cell.trim().to_owned())
            .collect(),
    )
}

/// `---`, `:--`, `--:` and friends: the row that separates a header from its
/// body and marks the lines above and below as one table.
fn is_separator_cell(cell: &str) -> bool {
    !cell.is_empty() && cell.chars().all(|c| c == '-' || c == ':')
}

/// Every code span in `text`, honouring backtick runs.
///
/// A run of *n* backticks opens a span that the next run of exactly *n*
/// closes, which is how a test name that itself contains a backtick —
/// `` ``authenticates a real `stripe` client end to end`` `` — is written in
/// a cell at all. One leading and one trailing space are stripped when both
/// are present, as CommonMark does, so the delimiter can be held off the
/// content.
fn code_spans(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;

    while i < chars.len() {
        if chars.get(i) != Some(&'`') {
            i += 1;
            continue;
        }
        let open_start = i;
        while chars.get(i) == Some(&'`') {
            i += 1;
        }
        let run = i - open_start;
        let content_start = i;

        let mut j = i;
        let mut close = None;
        while j < chars.len() {
            if chars.get(j) == Some(&'`') {
                let start = j;
                while chars.get(j) == Some(&'`') {
                    j += 1;
                }
                if j - start == run {
                    close = Some((start, j));
                    break;
                }
            } else {
                j += 1;
            }
        }

        let Some((close_start, close_end)) = close else {
            break; // An unclosed run is not a span; nothing after it can be one either.
        };
        let content: String = chars
            .get(content_start..close_start)
            .unwrap_or_default()
            .iter()
            .collect();
        out.push(strip_one_padding_space(content));
        i = close_end;
    }

    out
}

/// CommonMark's code-span rule: one leading and one trailing space are part
/// of the delimiter, not of the content, when both are present and the
/// content is not all spaces.
fn strip_one_padding_space(content: String) -> String {
    if content.starts_with(' ') && content.ends_with(' ') && !content.trim().is_empty() {
        let end = content.len().saturating_sub(1);
        return content.get(1..end).unwrap_or(&content).to_owned();
    }
    content
}

/// Whether `text` carries a `YYYY-MM-DD` anywhere.
///
/// Shape only, not validity: this exists so that a gap says *when* it was
/// found, and a check that also argued about leap years would fail rows for
/// a reason that has nothing to do with SDK parity.
fn contains_iso_date(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    chars.windows(10).any(|window| {
        window.iter().enumerate().all(|(index, c)| match index {
            4 | 7 => *c == '-',
            _ => c.is_ascii_digit(),
        })
    })
}

// --------------------------------------------------------------- code → doc

/// The suffix an SDK type must carry to be read as a merchant-facing
/// resource.
///
/// A marker rather than "every type with methods", for the reason
/// [`PARITY_TABLE_MARKER`] is one: both SDKs already spell their resource
/// types this way (`PaymentIntentsResource`, `BalanceResource`), and a check
/// that enumerated every `impl` would have to decide, file by file, which of
/// `HttpClient`, `TokenManager` and `CreateRefundParams` is a capability —
/// a judgement it would get wrong quietly rather than loudly.
///
/// The cost is the hole: a resource type named something else is invisible to
/// the code→doc direction. That is a naming convention enforced by nothing,
/// and it is written down here rather than left to be discovered.
const RESOURCE_TYPE_SUFFIX: &str = "Resource";

/// Resources whose parity rows spell them as a nested namespace, and the
/// spelling the rows use.
///
/// `CheckoutSessionsResource` snake-cases to `checkout_sessions`, but the
/// route is `/v1/checkout/sessions`, both SDKs deliberately expose it as
/// `client.checkout().sessions()` / `client.checkout.sessions`, and every
/// row in `docs/sdks/parity.md` has spelled it `checkout.sessions` since
/// 2026-09-04. The alias exists so the rows keep the spelling a merchant
/// reads rather than the one a type name happens to have; it is a table and
/// not a rule because there is no rule — `checkout` is a namespace type with
/// no operations, and nothing in the source says so.
const PARITY_NESTED_RESOURCES: [(&str, &str); 1] = [("checkout_sessions", "checkout.sessions")];

/// The capabilities one column spells differently from the row that records
/// them: `(column, the spelling that column declares, the row's spelling)`.
///
/// ADR-0015 decision 1 is that parity is **per capability, not per method
/// name**, and its "Alternatives considered" rejects method-name parity
/// outright: *"method-name parity is nearly meaningless across Rust and
/// TypeScript."* Everything else in the matrix has managed one spelling
/// anyway, because every other method is a single lower-case word. The one
/// that cannot is `invoices.mark_uncollectible`: `sdks/rust` may not spell
/// `markUncollectible` (`non_snake_case` is a rustc lint, not a preference)
/// and `sdks/nodejs` should not spell `mark_uncollectible` — Stripe's own
/// Node SDK, which merchants arrive from, calls it `markUncollectible`, and
/// it would otherwise be the one snake_case method in a camelCase package.
///
/// Without this table the gate would force one of those two, which is the
/// method-name parity the ADR rejected — a check deciding an API's public
/// spelling because it could not read two. It is a table and not a rule
/// (no "TypeScript may camel-case any row") deliberately: a rule would make
/// every future divergence silent, where an entry here is one line a reviewer
/// must be shown. Checked in both directions — an entry that exempts nothing
/// fails, in [`parity_outcome`].
const PARITY_COLUMN_SPELLINGS: [(&str, &str, &str); 1] = [(
    "sdks/nodejs",
    "invoices.markUncollectible",
    "invoices.mark_uncollectible",
)];

/// The row spelling `column`'s `declared` capability answers to, and the index
/// of the [`PARITY_COLUMN_SPELLINGS`] entry that says so.
///
/// `None` when the column spells the capability the way the rows do, which is
/// every capability but one.
fn canonical_capability(column: &str, declared: &str) -> Option<(usize, &'static str)> {
    PARITY_COLUMN_SPELLINGS
        .iter()
        .enumerate()
        .find(|(_, (col, spelled, _))| *col == column && *spelled == declared)
        .map(|(at, (_, _, canonical))| (at, *canonical))
}

/// Directory names under an SDK root that hold no shipped surface.
///
/// A resource declared in a test fixture is not a capability the SDK ships,
/// and enumerating one would demand a parity row for something no merchant
/// can call.
const PARITY_METHOD_SKIPPED_DIRS: [&str; 5] = ["tests", "test", "testing", "examples", "benches"];

/// Which language's literal rules [`code_only`] applies.
///
/// A two-variant enum rather than the list of quote characters it replaced on
/// 2026-09-06: Rust's literals are not describable as a set of delimiters —
/// `r#"…"#` ends on a delimiter that depends on how it opened, and a bare `'`
/// opens a lifetime far more often than a character literal — so the Rust arm
/// hands the question to [`end_of_literal`] instead of answering it again.
#[derive(Clone, Copy)]
enum SdkLanguage {
    Rust,
    TypeScript,
}

/// TypeScript's three string delimiters, the backtick included because a
/// template literal is the one that may cross a line break.
const TS_QUOTES: &[char] = &['"', '\'', '`'];

/// TypeScript member modifiers that may sit between the start of a line and
/// the method name, and that do not change what the member is.
const TS_MEMBER_MODIFIERS: [&str; 4] = ["public", "protected", "static", "override"];

/// One capability an SDK actually ships: `<resource>.<method>`, and where it
/// is declared.
struct SdkMethod {
    /// The row name this method requires, per the convention stated in
    /// `docs/sdks/parity.md`'s header.
    capability: String,
    /// Repo-relative path and 1-based line, so a failure can be pasted into
    /// an editor.
    file: String,
    line: usize,
}

/// Every merchant-callable method the SDK tree under `column` declares.
///
/// Source-scanned, like every other gate in this file and for the same
/// reason: compiling two SDKs in two languages to ask what they export would
/// make `cargo xtask verify` depend on a `cargo build` and a `tsc`, and the check
/// would then be unable to run on a tree that does not build — which is
/// exactly the tree someone needs it on.
///
/// **A column whose language this does not read contributes nothing**, so the
/// code→doc direction is silent for a hypothetical `sdks/kotlin` until
/// somebody teaches it that language. That is a known hole and is stated
/// here rather than left to be discovered; the doc→code direction still
/// covers such a column's rows.
fn sdk_methods(root: &Path, column: &str) -> Vec<SdkMethod> {
    let dir = root.join(column);
    let mut out = Vec::new();
    for path in parity_sources(&dir) {
        if !is_shipped_sdk_source(&dir, &path) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let file = relative(root, &path);
        match path.extension().and_then(|e| e.to_str()) {
            Some("rs") => rust_resource_methods(&text, &file, &mut out),
            Some(extension) if PARITY_TS_EXTENSIONS.contains(&extension) => {
                ts_resource_methods(&text, &file, &mut out);
            }
            _ => {}
        }
    }
    out
}

/// Whether `path` is part of what the SDK under `dir` ships, as opposed to
/// what it tests itself with.
fn is_shipped_sdk_source(dir: &Path, path: &Path) -> bool {
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        let stem_parts: Vec<&str> = name.split('.').collect();
        // `client.test.ts`, `client.spec.ts`: the second-to-last segment.
        if stem_parts.len() >= 3
            && stem_parts
                .get(stem_parts.len().saturating_sub(2))
                .is_some_and(|s| *s == "test" || *s == "spec")
        {
            return false;
        }
    }
    let Ok(inside) = path.strip_prefix(dir) else {
        return true;
    };
    !inside.components().any(|component| {
        component
            .as_os_str()
            .to_str()
            .is_some_and(|n| PARITY_METHOD_SKIPPED_DIRS.contains(&n))
    })
}

/// Every `pub async fn` declared directly in an `impl …Resource` block.
///
/// `pub async fn` and not `pub fn`: every merchant operation in
/// `sdks/rust/src/resources.rs` reaches the network, and the one `pub fn` on
/// a resource type (`CheckoutResource::sessions`) returns the nested resource
/// rather than performing an operation — a namespace accessor, which the
/// naming convention excludes along with constructors and private helpers.
fn rust_resource_methods(text: &str, file: &str, out: &mut Vec<SdkMethod>) {
    // Comments go first and `#[cfg(test)]` items second, not the other way
    // round: both passes preserve offsets, and a doc comment *quoting*
    // `#[cfg(test)]` would otherwise blank the live code beneath it and hide
    // every method that followed.
    let code = blank_cfg_test_items(&code_only(text, SdkLanguage::Rust));
    for (header_at, resource) in rust_resource_impls(&code) {
        let Some((body_start, body_end)) = code_block_span(&code, header_at) else {
            continue;
        };
        let Some(body) = code.get(body_start..body_end) else {
            continue;
        };
        let base_line = line_at_offset(&code, body_start);
        for (offset, line) in top_level_lines(body) {
            let Some(method) = declared_after(line, "pub async fn ") else {
                continue;
            };
            out.push(SdkMethod {
                capability: capability_name(&resource, &method),
                file: file.to_owned(),
                line: base_line + offset,
            });
        }
    }
}

/// Every inherent `impl` of a `…Resource` type in already-[`code_only`]
/// `text`: the byte offset of its header and the snake_case resource name.
///
/// Trait impls are skipped — `impl Debug for PaymentIntentsResource` declares
/// nothing a merchant calls by name — and so is any header this cannot read,
/// because a header misread as a resource would demand rows for methods that
/// are not capabilities.
fn rust_resource_impls(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut search = 0usize;
    while let Some(found) = text.get(search..).and_then(|rest| rest.find("impl")) {
        let at = search + found;
        search = at + "impl".len();
        if text
            .get(..at)
            .and_then(|before| before.chars().next_back())
            .is_some_and(is_ident_char)
        {
            continue; // `…_impl`, not the keyword.
        }
        let Some(brace) = text.get(search..).and_then(|rest| rest.find('{')) else {
            break;
        };
        let Some(header) = text.get(search..search + brace) else {
            continue;
        };
        if header.contains(" for ") {
            continue; // A trait impl declares the trait's methods, not the SDK's.
        }
        let Some(name) = impl_self_type(header) else {
            continue;
        };
        let Some(resource) = name.strip_suffix(RESOURCE_TYPE_SUFFIX) else {
            continue;
        };
        if resource.is_empty() {
            continue;
        }
        out.push((at, snake_case(resource)));
    }
    out
}

/// The bare type name an inherent `impl` header names, dropping the impl's
/// own generics (`impl<'a> CheckoutResource<'a>`) and the type's
/// (`CheckoutSessionsResource<'_>`).
fn impl_self_type(header: &str) -> Option<String> {
    let mut rest = header.trim_start();
    if rest.starts_with('<') {
        let inside = balanced_delimited(rest, 0, '<', '>')?;
        let consumed = inside.len() + 2;
        rest = rest.get(consumed..)?.trim_start();
    }
    let name: String = rest.chars().take_while(|c| is_ident_char(*c)).collect();
    if name.is_empty() { None } else { Some(name) }
}

/// Every method declared directly in a `…Resource` class body.
///
/// `constructor` and `#private` members are excluded by the naming
/// convention; a `private` member is excluded for the same reason a `#` one
/// is, even though TypeScript's `private` is only a compile-time promise.
///
/// A `class`, and not an object literal: both SDKs declare every resource as
/// one, and a scanner that also read object literals would have to decide
/// which of a module's objects is a resource — the judgement
/// [`RESOURCE_TYPE_SUFFIX`] exists to avoid making.
fn ts_resource_methods(text: &str, file: &str, out: &mut Vec<SdkMethod>) {
    let code = code_only(text, SdkLanguage::TypeScript);
    let mut search = 0usize;
    while let Some(found) = code.get(search..).and_then(|rest| rest.find("class ")) {
        let at = search + found;
        search = at + "class ".len();
        let name: String = code
            .get(search..)
            .unwrap_or_default()
            .trim_start()
            .chars()
            .take_while(|c| is_ident_char(*c))
            .collect();
        let Some(resource) = name.strip_suffix(RESOURCE_TYPE_SUFFIX) else {
            continue;
        };
        if resource.is_empty() {
            continue;
        }
        let resource = snake_case(resource);
        let Some((body_start, body_end)) = code_block_span(&code, search) else {
            continue;
        };
        let Some(body) = code.get(body_start..body_end) else {
            continue;
        };
        let base_line = line_at_offset(&code, body_start);
        for (offset, line) in top_level_lines(body) {
            let Some(method) = ts_method_name(line) else {
                continue;
            };
            out.push(SdkMethod {
                capability: capability_name(&resource, &method),
                file: file.to_owned(),
                line: base_line + offset,
            });
        }
        search = body_end;
    }
}

/// The name of the method this class-body line declares, if it declares one a
/// merchant can call.
fn ts_method_name(line: &str) -> Option<String> {
    let mut rest = line.trim();
    if rest.starts_with("private ") {
        return None;
    }
    loop {
        let stripped = TS_MEMBER_MODIFIERS
            .iter()
            .find_map(|modifier| rest.strip_prefix(*modifier).filter(|r| r.starts_with(' ')));
        match stripped {
            Some(next) => rest = next.trim_start(),
            None => break,
        }
    }
    rest = rest.strip_prefix("async ").unwrap_or(rest).trim_start();
    let name: String = rest.chars().take_while(|c| is_ident_char(*c)).collect();
    if name.is_empty() || name == "constructor" {
        return None;
    }
    // A member is a method only if its name is followed by a parameter list;
    // `readonly sessions: CheckoutSessionsResource;` is a field.
    let after = rest.get(name.len()..)?.trim_start();
    // …and a type parameter list may sit between the two: `async list<T>(…)`.
    // Skipping it was added 2026-09-06 after a mutation measured the gap —
    // before it, `async listAll<T>()` was read as a field and the gate stayed
    // green at `13 SDK method(s)` with an unrecorded method shipped. It is the
    // TypeScript-only half of a hole Rust never had, because `declared_after`
    // stops at the identifier and never looks for the paren at all.
    // (`13` was the enumeration on the tree that measurement was taken on;
    // it is 14 since `refunds.retrieve` landed in `bb8de92`, re-measured on
    // the rebased tree 2026-09-06 — the mutation still fails with exit 1.)
    let after = match after.starts_with('<') {
        true => {
            let inside = balanced_delimited(after, 0, '<', '>')?;
            after.get(inside.len() + 2..)?.trim_start()
        }
        false => after,
    };
    if !after.starts_with('(') {
        return None;
    }
    Some(name)
}

/// The identifier `line` declares after `keyword`, if it opens with it.
fn declared_after(line: &str, keyword: &str) -> Option<String> {
    let rest = line.trim().strip_prefix(keyword)?;
    let name: String = rest.chars().take_while(|c| is_ident_char(*c)).collect();
    if name.is_empty() { None } else { Some(name) }
}

/// `text` with every string literal, line comment and block comment replaced
/// by spaces, and every line break kept.
///
/// One lexer rather than a rule per caller. Byte offsets and line numbers
/// still address the original, so a failure can name `file:line`, and
/// everything downstream — finding an `impl`, matching its braces, deciding
/// which lines sit at the top level of a body — reads code and only code.
/// The alternative, a scan that skips lines opening with `//`, was measured
/// against this file's own fixtures on 2026-09-06: a doc comment carrying a
/// lone `{` ran the brace matcher off the end of the file and silently
/// enumerated nothing from that resource, which is the failure mode this
/// whole gate exists to make impossible.
///
/// `language` decides how a literal is recognised, because the two are not
/// the same problem:
///
/// * **Rust** defers to [`end_of_literal`], the lexer `verify-status`,
///   `verify-serde` and `verify-docs` already share — it knows `r#"…"#`,
///   `b"…"`, `c"…"`, `b'…'`, and the one ambiguity that matters here, a
///   character literal versus a lifetime. It is used rather than reimplemented
///   because a second, weaker Rust lexer beside a correct one is ADR-0016
///   standard 4, and because the weaker one **was** wrong: until 2026-09-06
///   this function treated `'` as never opening anything, so the `b'}'` that
///   `sdks/rust/src/webhooks.rs:321` has shipped since it was written left its
///   brace in the code stream. A single such literal inside an
///   `impl …Resource` truncates the body and silently drops every method after
///   it — measured that day: with the literal, adding an unrecorded
///   `pub async fn` to `PaymentIntentsResource` left the gate green at
///   `13 SDK method(s)`; without it, the same addition failed with exit 1. The
///   comment that used to sit here said "neither SDK contains one", which was
///   false when it was written. (`13` is the enumeration of the tree that
///   measurement was taken on. It is **14** since `refunds.retrieve` landed
///   in `bb8de92`; the mutation was re-run on the rebased tree on 2026-09-06
///   — `b'}'` followed by an unrecorded `pub async fn` in the same `impl`
///   still fails with exit 1, naming `sdks/rust/src/resources.rs:516`.)
/// * **TypeScript** keeps the character-by-character scan below: its
///   delimiters are `"`, `'` and the template-literal backtick, the one that
///   survives a line break, and none of them has Rust's prefix or lifetime
///   ambiguity.
fn code_only(text: &str, language: SdkLanguage) -> String {
    /// Where the scan is, between characters.
    enum State {
        Code,
        Str(char),
        LineComment,
        /// Inside `/* … */`, carrying how many are open.
        ///
        /// A count and not a flag because **Rust block comments nest** and
        /// TypeScript's do not. Measured 2026-09-06, before the count existed:
        /// a commented-out `pub async fn` sitting after an inner `/* … */`
        /// inside an outer one was enumerated as shipped, and the gate
        /// *demanded a parity row for a method that does not exist*. That is
        /// the false positive `verify-status`'s own history warns about — the
        /// cheapest way to clear one is to delete the honest comment.
        BlockComment(usize),
    }

    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut state = State::Code;
    let mut escaped = false;
    let mut i = 0usize;

    while let Some(&c) = chars.get(i) {
        let next = chars.get(i + 1).copied();
        match state {
            State::Code => {
                if c == '/' && next == Some('/') {
                    state = State::LineComment;
                    out.push_str("  ");
                    i += 2;
                    continue;
                }
                if c == '/' && next == Some('*') {
                    state = State::BlockComment(1);
                    out.push_str("  ");
                    i += 2;
                    continue;
                }
                if matches!(language, SdkLanguage::Rust) {
                    if let Some(end) = end_of_literal(&chars, i) {
                        for j in i..end {
                            out.push(if chars.get(j) == Some(&'\n') {
                                '\n'
                            } else {
                                ' '
                            });
                        }
                        i = end;
                        continue;
                    }
                    out.push(c);
                    i += 1;
                    continue;
                }
                if TS_QUOTES.contains(&c) {
                    state = State::Str(c);
                    out.push(' ');
                    i += 1;
                    continue;
                }
                out.push(c);
            }
            State::Str(quote) => {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == quote {
                    state = State::Code;
                } else if c == '\n' && quote != '`' {
                    // Neither language lets a `"` or `'` literal cross a line
                    // break, so an unterminated one ends here rather than
                    // swallowing the rest of the file.
                    state = State::Code;
                }
                out.push(if c == '\n' { '\n' } else { ' ' });
            }
            State::LineComment => {
                if c == '\n' {
                    state = State::Code;
                }
                out.push(if c == '\n' { '\n' } else { ' ' });
            }
            State::BlockComment(depth) => {
                if matches!(language, SdkLanguage::Rust) && c == '/' && next == Some('*') {
                    state = State::BlockComment(depth.saturating_add(1));
                    out.push_str("  ");
                    i += 2;
                    continue;
                }
                if c == '*' && next == Some('/') {
                    state = match depth.saturating_sub(1) {
                        0 => State::Code,
                        still_open => State::BlockComment(still_open),
                    };
                    out.push_str("  ");
                    i += 2;
                    continue;
                }
                out.push(if c == '\n' { '\n' } else { ' ' });
            }
        }
        i += 1;
    }
    out
}

/// The balanced `{ … }` at or after `from` in already-[`code_only`] text, as
/// byte offsets of its contents.
fn code_block_span(code: &str, from: usize) -> Option<(usize, usize)> {
    let mut depth = 0usize;
    let mut body_start = None;
    for (offset, c) in code.char_indices().skip_while(|(offset, _)| *offset < from) {
        if c == '{' {
            depth += 1;
            if depth == 1 {
                body_start = Some(offset + 1);
            }
        } else if c == '}' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return body_start.map(|start| (start, offset));
            }
        }
    }
    None
}

/// The lines of an already-[`code_only`] body that start at brace depth zero,
/// as `(0-based line offset within the body, line)`.
///
/// Depth, rather than indentation, because rustfmt and prettier are both free
/// to re-indent and neither is free to re-nest: a `pub async fn` inside
/// another function's body is not a resource method, and an indentation rule
/// would have to guess.
fn top_level_lines(code_body: &str) -> Vec<(usize, &str)> {
    let mut depth_at_line_start = vec![0usize];
    let mut depth = 0usize;
    for c in code_body.chars() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            '\n' => depth_at_line_start.push(depth),
            _ => {}
        }
    }
    code_body
        .lines()
        .enumerate()
        .filter(|(offset, _)| depth_at_line_start.get(*offset) == Some(&0))
        .collect()
}

/// The 1-based line `offset` falls on in `text`.
fn line_at_offset(text: &str, offset: usize) -> usize {
    1 + text
        .get(..offset)
        .map(|before| before.matches('\n').count())
        .unwrap_or(0)
}

/// `PaymentIntents` → `payment_intents`.
fn snake_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for (index, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if index > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// `<resource>.<method>`, in the spelling `docs/sdks/parity.md`'s rows use.
fn capability_name(resource: &str, method: &str) -> String {
    let spelled = PARITY_NESTED_RESOURCES
        .iter()
        .find(|(from, _)| *from == resource)
        .map_or(resource, |(_, to)| to);
    format!("{spelled}.{method}")
}

/// The capability a row names, if it names one.
///
/// A capability row opens with a code span holding a dotted lowercase path
/// (`` `payment_intents.create` ``); every other row states a behaviour that
/// spans methods (`An amount outside 0..=2^53-1 is refused …`) and is checked
/// by the cell rules alone. Opening with the span is load-bearing rather than
/// merely tidy: `docs/sdks/parity.md` also carries rows that *mention* a
/// dotted code span mid-sentence — the `checkout.session.expired` event-type
/// rows — and reading one of those as a capability would demand an SDK method
/// that should not exist.
fn row_capability(capability_cell: &str) -> Option<String> {
    let trimmed = capability_cell.trim();
    if !trimmed.starts_with('`') {
        return None;
    }
    let first = code_spans(trimmed).into_iter().next()?;
    is_capability_path(&first).then_some(first)
}

/// Whether `text` has the shape `<segment>(.<segment>)+`, each segment a
/// lowercase-initial identifier.
fn is_capability_path(text: &str) -> bool {
    let segments: Vec<&str> = text.split('.').collect();
    if segments.len() < 2 {
        return false;
    }
    segments.iter().all(|segment| {
        segment
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase())
            && segment.chars().all(is_ident_char)
    })
}

/// Whether every cell of `row` records a dated `⛔` gap.
///
/// The one thing that lets a row name a capability neither SDK has: ADR-0015
/// allows a planned capability to be written down before it exists — the
/// `events.retrieve` row has been ⛔/⛔ since 2026-09-03 — and deleting such a
/// row to satisfy the doc→code direction would lose exactly the record the
/// matrix is for. A row with one ✅ cell is not this: something claims to
/// ship it, and the claim is what the check is asking about.
fn is_planned_gap_row(row: &ParityRow) -> bool {
    !row.cells.is_empty()
        && row
            .cells
            .iter()
            .all(|cell| cell.trim().starts_with('⛔') && contains_iso_date(cell))
}

/// Every test name declared under `dir`, by the conventions of whichever
/// language declared it.
fn test_names_in(dir: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for path in parity_sources(dir) {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        match path.extension().and_then(|e| e.to_str()) {
            Some("rs") => rust_test_names(&text, &mut out),
            Some("dart") => dart_test_names(&text, &mut out),
            Some(extension) if PARITY_TS_EXTENSIONS.contains(&extension) => {
                ts_test_names(&text, &mut out);
            }
            _ => {}
        }
    }
    out
}

/// Every file under `dir` this check knows how to read, skipping
/// [`PARITY_SKIPPED_DIRS`].
fn parity_sources(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let skipped = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| PARITY_SKIPPED_DIRS.contains(&n));
            if !skipped {
                out.extend(parity_sources(&path));
            }
        } else {
            out.push(path);
        }
    }
    out
}

/// Every `fn` in `text` that an attribute marks as a test, and that no
/// attribute marks as ignored.
///
/// `#[ignore]`d functions are deliberately **not** collected: AGENTS.md's
/// second rule makes an ignored test a declaration that the behaviour is
/// unbuilt, and a matrix cell that cited one would claim a capability is
/// proven by a test that never runs.
fn rust_test_names(text: &str, out: &mut BTreeSet<String>) {
    let lines: Vec<&str> = text.lines().collect();
    for (index, line) in lines.iter().enumerate() {
        let Some(name) = rust_fn_name(line) else {
            continue;
        };
        if attributes_mark_a_live_test(&lines, index) {
            out.insert(name);
        }
    }
}

/// The name of the function this line declares, if it declares one.
fn rust_fn_name(line: &str) -> Option<String> {
    let mut rest = line.trim();
    loop {
        let stripped = [
            "pub(crate) ",
            "pub ",
            "async ",
            "const ",
            "unsafe ",
            "extern ",
        ]
        .iter()
        .find_map(|prefix| rest.strip_prefix(prefix));
        match stripped {
            Some(next) => rest = next.trim_start(),
            None => break,
        }
    }
    let rest = rest.strip_prefix("fn ")?;
    let name: String = rest.chars().take_while(|c| is_ident_char(*c)).collect();
    if name.is_empty() {
        return None;
    }
    let after = rest.get(name.len()..)?.trim_start();
    if !after.starts_with('(') && !after.starts_with('<') {
        return None;
    }
    Some(name)
}

/// Walks back over the attributes and doc comments above `index`: true when
/// one of them names a test harness and none of them ignores it.
fn attributes_mark_a_live_test(lines: &[&str], index: usize) -> bool {
    let mut found_test = false;
    let mut i = index;
    while i > 0 {
        i -= 1;
        let Some(line) = lines.get(i) else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        if !trimmed.starts_with("#[") {
            break; // Anything else ends the attribute block.
        }
        if trimmed.starts_with("#[ignore") {
            return false;
        }
        // `#[test]`, `#[tokio::test]`, `#[test_log::test(tokio::test)]`.
        if trimmed.contains("test") {
            found_test = true;
        }
    }
    found_test
}

/// Every `it("…")` / `test("…")` title in `text`.
///
/// Deliberately textual, like every other scan in this file. `it.skip(` and
/// `it.each(` do not match, because the character after the keyword must be
/// `(`; `submit(` and `unit(` do not match, because the character before it
/// must not be part of an identifier.
fn ts_test_names(text: &str, out: &mut BTreeSet<String>) {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;

    while i < chars.len() {
        let Some(after_keyword) = ts_test_keyword_at(&chars, i) else {
            i += 1;
            continue;
        };
        let mut j = after_keyword;
        while chars.get(j).is_some_and(|c| c.is_whitespace()) {
            j += 1;
        }
        let Some(&quote) = chars.get(j) else {
            break;
        };
        if quote != '"' && quote != '\'' && quote != '`' {
            i += 1;
            continue;
        }
        j += 1;

        let mut title = String::new();
        let mut closed = false;
        while let Some(&c) = chars.get(j) {
            j += 1;
            if c == '\\' {
                if let Some(&escaped) = chars.get(j) {
                    j += 1;
                    title.push(match escaped {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        other => other,
                    });
                }
                continue;
            }
            if c == quote {
                closed = true;
                break;
            }
            if c == '\n' && quote != '`' {
                break; // An unterminated single-line string is not a title.
            }
            title.push(c);
        }

        if closed && !title.is_empty() {
            out.insert(title);
        }
        i = j.max(i + 1);
    }
}

/// If `it(` or `test(` starts at `i` and is not part of a longer identifier
/// or a member expression, the index just past the `(`.
fn ts_test_keyword_at(chars: &[char], i: usize) -> Option<usize> {
    for keyword in ["it", "test"] {
        let letters: Vec<char> = keyword.chars().collect();
        let end = i + letters.len();
        if chars.get(i..end) != Some(letters.as_slice()) {
            continue;
        }
        if chars.get(end) != Some(&'(') {
            continue;
        }
        let preceded = i
            .checked_sub(1)
            .and_then(|p| chars.get(p))
            .is_some_and(|c| is_ident_char(*c) || *c == '.');
        if preceded {
            continue;
        }
        return Some(end + 1);
    }
    None
}

/// Every `test('…')`, `testWidgets('…')` and `group('…')` title in `text`.
///
/// Modelled on [`ts_test_names`] — a character walk, not a regex, for the
/// same reason. Handles both quote characters, backslash escapes, and Dart's
/// raw strings (`r'…'`, `r"…"`), where a backslash is literal rather than an
/// escape.
///
/// **A skipped test is not collected**, and neither is anything inside a
/// skipped `group`. `test('x', skip: true)` and `test('x', skip: 'reason')`
/// are Dart's spelling of Rust's `#[ignore]`, and [`rust_test_names`]' doc
/// comment says why an ignored test must not satisfy a ✅ cell: the behaviour
/// it names never actually runs. `skip: false` is not a skip and does not
/// suppress collection.
///
/// `package:test` skips a whole `group`'s contents when the *group* carries
/// `skip:`, so this walk skips past a skipped call's entire argument list
/// rather than only dropping its own title. Until 2026-09-14 it dropped only
/// the title: `group('g', () { test('t', …); }, skip: true)` still offered
/// `t` to a ✅ cell, and `t` never ran. Measured on this repository's own
/// reader on that date.
///
/// **Comments and string literals are not code.** A `// test('x', …)` left
/// behind by somebody disabling a test, or a `test('…')` quoted inside a
/// Dart string, used to be collected the same way a live declaration was —
/// the same class of false positive, reached by an easier route.
fn dart_test_names(text: &str, out: &mut BTreeSet<String>) {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;

    while i < chars.len() {
        if let Some(next) = dart_skip_comment(&chars, i) {
            i = next;
            continue;
        }
        let Some(after_keyword) = dart_test_keyword_at(&chars, i) else {
            // Not a declaration: a string literal here is data, and its
            // contents must not be walked as though they were source.
            if matches!(chars.get(i), Some('\'') | Some('"')) {
                i = skip_dart_string_literal(&chars, i, dart_is_raw_quote(&chars, i));
                continue;
            }
            i += 1;
            continue;
        };
        let mut j = after_keyword;
        while chars.get(j).is_some_and(|c| c.is_whitespace()) {
            j += 1;
        }

        let mut raw = false;
        if chars.get(j) == Some(&'r') && matches!(chars.get(j + 1), Some('\'') | Some('"')) {
            raw = true;
            j += 1;
        }

        let Some(&quote) = chars.get(j) else {
            break;
        };
        if quote != '\'' && quote != '"' {
            i += 1;
            continue;
        }
        j += 1;

        let mut title = String::new();
        let mut closed = false;
        while let Some(&c) = chars.get(j) {
            j += 1;
            if !raw && c == '\\' {
                if let Some(&escaped) = chars.get(j) {
                    j += 1;
                    title.push(match escaped {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        other => other,
                    });
                }
                continue;
            }
            if c == quote {
                closed = true;
                break;
            }
            if c == '\n' {
                break; // An unterminated single-line string is not a title.
            }
            title.push(c);
        }

        if closed && !title.is_empty() {
            if dart_call_is_skipped(&chars, j) {
                // Past the whole call, not just past the title: a skipped
                // `group`'s own `test(…)` calls are skipped with it.
                i = dart_end_of_call(&chars, j).max(i + 1);
                continue;
            }
            out.insert(title);
        }
        i = j.max(i + 1);
    }
}

/// If a `//` or `/* … */` comment starts at `i`, the index just past it.
fn dart_skip_comment(chars: &[char], i: usize) -> Option<usize> {
    if chars.get(i) != Some(&'/') {
        return None;
    }
    match chars.get(i + 1) {
        Some('/') => {
            let mut j = i + 2;
            while chars.get(j).is_some_and(|c| *c != '\n') {
                j += 1;
            }
            Some(j)
        }
        Some('*') => {
            let mut j = i + 2;
            while j < chars.len() {
                if chars.get(j) == Some(&'*') && chars.get(j + 1) == Some(&'/') {
                    return Some(j + 2);
                }
                j += 1;
            }
            Some(chars.len())
        }
        _ => None,
    }
}

/// Whether the quote at `i` opens one of Dart's raw strings (`r'…'`).
fn dart_is_raw_quote(chars: &[char], i: usize) -> bool {
    i.checked_sub(1)
        .and_then(|p| chars.get(p))
        .is_some_and(|&prev| {
            prev == 'r'
                && !i
                    .checked_sub(2)
                    .and_then(|p| chars.get(p))
                    .is_some_and(|c| is_ident_char(*c))
        })
}

/// The index just past the `)` closing the call whose argument list continues
/// at `start` — used to step over a skipped call's whole body, including any
/// `test(…)` declarations nested in it.
fn dart_end_of_call(chars: &[char], start: usize) -> usize {
    let mut depth: i32 = 0;
    let mut i = start;
    while let Some(&c) = chars.get(i) {
        if let Some(next) = dart_skip_comment(chars, i) {
            i = next;
            continue;
        }
        if c == '\'' || c == '"' {
            i = skip_dart_string_literal(chars, i, dart_is_raw_quote(chars, i));
            continue;
        }
        match c {
            '(' | '{' | '[' => depth += 1,
            ')' if depth == 0 => return i + 1,
            ')' | '}' | ']' => depth -= 1,
            _ => {}
        }
        i += 1;
    }
    chars.len()
}

/// If `test(`, `testWidgets(` or `group(` starts at `i` and is not part of a
/// longer identifier or a member expression, the index just past the `(`.
fn dart_test_keyword_at(chars: &[char], i: usize) -> Option<usize> {
    for keyword in ["testWidgets", "test", "group"] {
        let letters: Vec<char> = keyword.chars().collect();
        let end = i + letters.len();
        if chars.get(i..end) != Some(letters.as_slice()) {
            continue;
        }
        if chars.get(end) != Some(&'(') {
            continue;
        }
        let preceded = i
            .checked_sub(1)
            .and_then(|p| chars.get(p))
            .is_some_and(|c| is_ident_char(*c) || *c == '.');
        if preceded {
            continue;
        }
        return Some(end + 1);
    }
    None
}

/// Whether the call whose argument list continues at `start` (just past the
/// title argument's closing quote) carries a top-level `skip:` argument whose
/// value is not `false`.
///
/// Walks the rest of the argument list tracking bracket depth so that a
/// nested call's own `skip:` — or a `skip` string inside a tag list — does
/// not get mistaken for this call's own named argument, and skips over every
/// string literal it passes so a stray `)` or `:` inside one cannot desync
/// the depth count. Stops at the `)` that closes the call itself.
fn dart_call_is_skipped(chars: &[char], start: usize) -> bool {
    let mut depth: i32 = 0;
    let mut i = start;

    while let Some(&c) = chars.get(i) {
        // A `skip:` written in a comment is not an argument, and an
        // apostrophe in one ("the payer's window") is not a string.
        if let Some(next) = dart_skip_comment(chars, i) {
            i = next;
            continue;
        }
        if c == '\'' || c == '"' {
            i = skip_dart_string_literal(chars, i, dart_is_raw_quote(chars, i));
            continue;
        }
        match c {
            '(' | '{' | '[' => {
                depth += 1;
                i += 1;
                continue;
            }
            ')' if depth == 0 => return false, // The call's own closing paren.
            ')' | '}' | ']' => {
                depth -= 1;
                i += 1;
                continue;
            }
            _ => {}
        }

        let preceded_by_ident = i
            .checked_sub(1)
            .and_then(|p| chars.get(p))
            .is_some_and(|c2| is_ident_char(*c2));
        if depth == 0
            && !preceded_by_ident
            && chars.get(i..i + 4) == Some(['s', 'k', 'i', 'p'].as_slice())
            && !chars.get(i + 4).is_some_and(|c2| is_ident_char(*c2))
        {
            let mut k = i + 4;
            while chars.get(k).is_some_and(|c2| c2.is_whitespace()) {
                k += 1;
            }
            if chars.get(k) == Some(&':') {
                k += 1;
                while chars.get(k).is_some_and(|c2| c2.is_whitespace()) {
                    k += 1;
                }
                if chars.get(k) == Some(&'\'') || chars.get(k) == Some(&'"') {
                    return true; // A reason string means "skipped".
                }
                return chars.get(k..k + 4) == Some(['t', 'r', 'u', 'e'].as_slice());
            }
        }
        i += 1;
    }
    false
}

/// The index just past the string literal (single- or double-quoted) that
/// starts at `start`, honouring Dart's raw-string rule that a backslash
/// inside `r'…'`/`r"…"` is literal rather than an escape.
fn skip_dart_string_literal(chars: &[char], start: usize, raw: bool) -> usize {
    let Some(&quote) = chars.get(start) else {
        return start;
    };
    let mut i = start + 1;
    while let Some(&c) = chars.get(i) {
        if !raw && c == '\\' {
            i += 2;
            continue;
        }
        i += 1;
        if c == quote || c == '\n' {
            break;
        }
    }
    i
}

// ---------------------------------------------------------------------------
// verify-links
// ---------------------------------------------------------------------------

/// Fail if a tracked Markdown file links to a path this repository does not
/// track.
///
/// # Why this is a gate and not a report
///
/// Until 2026-09-05 `cargo xtask docs-check` ran `verify-status` and then printed
/// `note: link checking is not implemented yet`. Every claim this repository
/// makes about itself is machine-checked *except* the one it makes most
/// often: that the document you are reading points at the file it names.
/// `docs/plans/step9-notes/release-claims-review.md`'s own mutation table
/// (row M3) records breaking a link and watching `cargo xtask docs-check` exit 0.
/// This is the check that row asked for.
///
/// # What is checked, and what is deliberately not
///
/// Checked: every inline link and image destination, and every reference
/// definition, in every file `git ls-files` reports with a `.md` extension,
/// whose destination is a repository path. "Resolves" means the path — after
/// a `#fragment` and a `:line` suffix are stripped and `.`/`..` are folded —
/// is either a tracked file or a directory that contains one. Tracked, not
/// merely present on disk: a link to a build artefact or to a scratch file
/// that is only in the working tree resolves on the author's machine and
/// nowhere else.
///
/// Deliberately **not** checked, so that nobody mistakes a green run for more
/// than it is:
///
/// * **`#anchor` fragments.** Resolving one means agreeing with GitHub's
///   heading-slug algorithm — including its emoji handling, its duplicate
///   suffixes and its `<a name>` support — and disagreeing with it silently
///   turns a correct link into a build failure. A fragment is stripped before
///   the path is resolved, so `docs/flows/money.md#rounding` proves the file
///   exists and says nothing about the heading.
/// * **`http(s)://` URLs.** They need the network, they go stale for reasons
///   outside this repository, and a gate that fails because someone else's
///   site is down gets disabled. `verify-citations` is the deliberate
///   exception: it resolves the *ids this repository cites as evidence*,
///   which are claims about our own history rather than about the internet.
/// * **`mailto:` targets.**
/// * **Reference *usages*** (`[text][label]` with no definition). Only the
///   definitions are resolved; a dangling label renders as literal text
///   rather than as a wrong link, which is visible to a reader in a way a
///   silently-wrong path is not.
fn verify_links(root: &Path) -> Result<(), String> {
    let tracked = tracked_paths(root)?;
    let files: BTreeSet<&str> = tracked.iter().map(String::as_str).collect();
    let dirs = ancestor_directories(&tracked);

    let markdown: Vec<&String> = tracked.iter().filter(|p| p.ends_with(".md")).collect();
    let mut problems = Vec::new();
    let mut checked = 0usize;

    for path in &markdown {
        let text = fs::read_to_string(root.join(path)).map_err(|e| format!("{path}: {e}"))?;
        for link in doc_links(&text) {
            let Some(target_path) = resolvable_path(&link.target) else {
                continue;
            };
            checked += 1;
            match resolve_against(path, &target_path) {
                Some(resolved) => {
                    if !files.contains(resolved.as_str()) && !dirs.contains(resolved.as_str()) {
                        problems.push(format!(
                            "{path}:{}: {} -> {resolved}",
                            link.line, link.target
                        ));
                    }
                }
                None => problems.push(format!(
                    "{path}:{}: {} -> escapes the repository root",
                    link.line, link.target
                )),
            }
        }
    }

    if !problems.is_empty() {
        return Err(format!(
            "{} broken link(s) — each is `file:line: target -> resolved path`:\n  - {}",
            problems.len(),
            problems.join("\n  - ")
        ));
    }

    println!(
        "verify-links: ok — {checked} repository link(s) in {} tracked markdown file(s) resolve to a tracked path (anchors and http(s) URLs are not checked)",
        markdown.len()
    );
    Ok(())
}

/// Every path `git ls-files` reports, repo-relative, in git's own order.
///
/// `git ls-files` rather than a directory walk, and `-z` rather than the
/// default: the default quotes and escapes any path that is not plain ASCII,
/// which would make a link to such a file look broken. Asking git also means
/// an untracked scratch file — a rendered diagram, a downloaded log, an
/// agent's notes — can never satisfy a link, which is the property that makes
/// a green `verify-links` mean anything on a fresh clone.
fn tracked_paths(root: &Path) -> Result<Vec<String>, String> {
    let output = std::process::Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("running `git ls-files`: {e}"))?;

    if !output.status.success() {
        return Err(format!(
            "`git ls-files` failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    Ok(String::from_utf8_lossy(&output.stdout)
        .split('\0')
        .filter(|entry| !entry.is_empty())
        .map(str::to_owned)
        .collect())
}

/// The scope every **publishable** npm package in this repository is named
/// under, since the organisation rename of 2026-09-04 (`vaam-store` ->
/// `vaam-apps`) and the package rename of 2026-09-05.
///
/// The scope is the organisation; the package name keeps `vpay`, so
/// `@vaam-apps/vpay-sdk` says both who ships it and what it is.
const NPM_PUBLISHABLE_PREFIX: &str = "@vaam-apps/vpay-";

/// The names those packages carried before 2026-09-05.
///
/// Nothing was ever published under any of them (`npm view` answered `E404`
/// for all three on 2026-09-05, recorded in `docs/status.md`), so these are
/// retired rather than deprecated: an occurrence outside the allowlist below
/// is a reference that no longer resolves, not a compatibility note.
const NPM_RETIRED_NAMES: [&str; 3] = ["@vpay/sdk", "@vpay/stripe-js", "@vpay/stripe-compat"];

/// Where a retired name is a **record** rather than a reference.
///
/// * `docs/plans/` — closed, dated plan and step notes. Rewriting them would
///   falsify a record of what was run on a day when the name was correct.
/// * `docs/adr/` — AGENTS.md makes ADRs immutable ("supersede, never edit").
/// * `docs/status.md` — the dated entry recording the rename has to spell
///   what it renamed.
/// * `docs/status/` — added 2026-09-11, and it is the same record. That entry
///   was on `docs/status.md` when this list was written; the split that turned
///   a 6 151-line page into an archive moved it, verbatim, to
///   `docs/status/gates.md`, and this gate failed on seven occurrences the
///   moment it did. The allowlist is prefix-matched, so `docs/status.md` does
///   **not** cover `docs/status/…`. This entry is widened deliberately and not
///   to make a build green: the reason `docs/status.md` was exempt — a dated
///   record of a rename has to spell what it renamed — is true of every page
///   under `docs/status/`, which is where those records now live.
/// * `.xtask/src/main.rs` — this file. The check cannot name what it forbids
///   without containing it, and neither can its tests. The cost is stated
///   rather than hidden: a retired name that reappears *in this file* is the
///   one place this gate cannot see.
const NPM_RETIRED_NAME_ALLOWED: [&str; 5] = [
    "docs/plans/",
    "docs/adr/",
    "docs/status.md",
    "docs/status/",
    ".xtask/src/main.rs",
];

/// The one Kotlin file that may build an icon, and the one web module (a
/// file named `icons.tsx` or `icons.ts`) that may carry an icon `<svg>`.
const ICONS_KOTLIN_FILE: &str = "Glyphs.kt";

/// npm packages that ship an icon set. `feather-icons` is the only one that
/// is allowed; the rest are named so adding one fails here.
const ICON_PACKAGES: [&str; 18] = [
    "lucide",
    "react-icons",
    "@heroicons",
    "heroicons",
    "@tabler",
    "phosphor",
    "@phosphor-icons",
    "@fortawesome",
    "fontawesome",
    "@mui/icons-material",
    "react-feather",
    "@radix-ui/react-icons",
    "bootstrap-icons",
    "remixicon",
    "ionicons",
    "@iconify",
    "material-symbols",
    "@material-design-icons",
];

/// True when `code` names Flutter's Material `Icons.` class: `Icons.` not
/// preceded by an identifier character, so `FeatherIcons.` and `MyIcons.` are not.
fn has_material_icons(code: &str) -> bool {
    code.match_indices("Icons.").any(|(at, _)| {
        !code[..at]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$')
    })
}

/// Feather (feathericons.com, the `feather-icons` package, MIT) is the only
/// icon set: nothing else draws an icon in the Kotlin, the Swift or the web
/// code. Logos of payment rails and operators are not icons and come from the
/// server as images, so nothing here reads them.
///
/// * Kotlin (`*.kt`, `*.kts`, `*.xml` under a `drawable` directory): no
///   `androidx.compose.material.icons`, no `Icons.`, no `material-icons`
///   dependency, no `ImageVector.Builder` outside `Glyphs.kt`, no vector
///   drawable.
/// * Swift (`*.swift`): no `systemName:`, which is an SF Symbol.
/// * Web: no icon package in a `package.json` other than `feather-icons`, no
///   import of one, and no `<svg` in a `*.tsx`, `*.ts`, `*.jsx` or `*.html`
///   file other than a module named `icons.tsx` or `icons.ts`.
///
/// * Dart (`*.dart`): no `Icons.` (Material) and no `CupertinoIcons`; the icons
///   come from `FeatherIcons` of the pinned `feather_icons` package.
fn verify_icons(root: &Path) -> Result<(), String> {
    let tracked = tracked_paths(root)?;
    let mut problems = Vec::new();
    let mut scanned = 0usize;

    for path in &tracked {
        let kind = if path.ends_with(".kt") || path.ends_with(".kts") {
            "kotlin"
        } else if path.ends_with(".swift") {
            "swift"
        } else if path.ends_with(".dart") {
            "dart"
        } else if path.ends_with("package.json") {
            "package"
        } else if [".ts", ".tsx", ".js", ".jsx", ".mjs", ".html"]
            .iter()
            .any(|ext| path.ends_with(ext))
        {
            "web"
        } else if path.ends_with(".xml") && path.contains("/drawable") {
            "xml"
        } else {
            continue;
        };
        // Documentation, the generated lockfile and this crate's own rules
        // and tests are about icons, not drawing them.
        if path.starts_with("docs/") || path.starts_with(".xtask/") || path.starts_with(".agents/")
        {
            continue;
        }
        let Ok(text) = fs::read_to_string(root.join(path)) else {
            continue;
        };
        scanned += 1;
        let file_name = path.rsplit('/').next().unwrap_or(path);
        if kind == "xml" {
            if text.contains("<vector") {
                problems.push(format!(
                    "{path}: a vector drawable is an icon outside the Feather set — draw it from Feather's path data in Glyphs.kt"
                ));
            }
            continue;
        }

        for (index, line) in text.lines().enumerate() {
            let at = format!("{path}:{}", index + 1);
            let code = line.trim_start();
            let comment = code.starts_with("//") || code.starts_with('*') || code.starts_with("/*");
            match kind {
                "kotlin" if !comment => {
                    if code.contains("androidx.compose.material.icons")
                        || code.contains("material-icons")
                        || code.contains("material.icons")
                    {
                        problems.push(format!(
                            "{at}: a Material icon package — use Glyph(...) from Glyphs.kt"
                        ));
                    } else if code.contains("Icons.") {
                        problems.push(format!(
                            "{at}: `Icons.` is a Material icon — use Glyph(...) from Glyphs.kt"
                        ));
                    } else if code.contains("ImageVector.Builder") && file_name != ICONS_KOTLIN_FILE
                    {
                        problems.push(format!(
                            "{at}: an icon built outside {ICONS_KOTLIN_FILE} — the only glyph file"
                        ));
                    }
                }
                "dart" if !comment => {
                    if code.contains("CupertinoIcons") {
                        problems.push(format!(
                            "{at}: `CupertinoIcons` is not Feather — use `FeatherIcons` from package:feather_icons"
                        ));
                    } else if has_material_icons(code) {
                        problems.push(format!(
                            "{at}: `Icons.` is a Material icon — use `FeatherIcons` from package:feather_icons"
                        ));
                    }
                }
                "swift" if !comment && code.contains("systemName:") => {
                    problems.push(format!("{at}: `systemName:` is an SF Symbol — draw the Feather icon from FeatherIcons.swift"));
                }
                "package" => {
                    for package in ICON_PACKAGES {
                        if code.starts_with(&format!("\"{package}"))
                            || code.contains(&format!("\"{package}-"))
                        {
                            problems.push(format!("{at}: `{package}` is an icon set other than Feather — use `feather-icons`"));
                        }
                    }
                }
                "web" if !comment => {
                    for package in ICON_PACKAGES {
                        if (code.starts_with("import")
                            || code.contains("require(")
                            || code.contains("from \""))
                            && code.contains(&format!("\"{package}"))
                        {
                            problems.push(format!("{at}: `{package}` is an icon set other than Feather — use the icon module"));
                        }
                    }
                    let is_icon_module = matches!(file_name, "icons.tsx" | "icons.ts");
                    if code.contains("<svg") && !is_icon_module {
                        problems.push(format!(
                            "{at}: an inline `<svg` outside the icon module (icons.tsx)"
                        ));
                    }
                }
                _ => {}
            }
        }
    }

    if problems.is_empty() {
        println!(
            "verify-icons: ok — {scanned} Kotlin, Swift, Dart and web file(s) read; every icon is Feather"
        );
        Ok(())
    } else {
        Err(format!(
            "verify-icons: {} icon(s) outside the Feather set:\n  {}",
            problems.len(),
            problems.join("\n  ")
        ))
    }
}

/// Every publishable npm manifest is publishable **honestly**, and no retired
/// package name survives outside the places that record history.
///
/// # Why this is a gate rather than a convention
///
/// Measured on 2026-09-05, on the branch that performed the rename: deleting
/// `publishConfig.access` from `sdks/nodejs/package.json` — the one line that
/// stands between `npm publish` and `E402 payment required` on a scoped
/// package — was caught by **nothing**. Not `pnpm install --frozen-lockfile`,
/// not `pnpm -r typecheck`, not `cargo xtask lint-web`, not `cargo xtask test-web`, not any
/// of the five `cargo xtask verify` gates. Renaming a package's own `name` field
/// back to its retired spelling was likewise not caught by the lockfile: pnpm
/// keys `importers` by *directory*, so a workspace package's own name is not
/// in `pnpm-lock.yaml` at all and `--frozen-lockfile` exits 0. Only a
/// *dependent's* dependency key is checked there.
///
/// So the two properties the 2026-09-05 rename actually depends on had no
/// mechanical guard. This is that guard.
///
/// # The two rules
///
/// 1. **A manifest under `sdks/` that is not `"private": true` is
///    publishable, and must look it**: the [`NPM_PUBLISHABLE_PREFIX`] scope,
///    `publishConfig.access: "public"` (a scoped package defaults to
///    `restricted`), a `repository` naming this repository, a `license`, a
///    `files` allowlist naming `dist`, an entry point under `./dist/`, and a
///    `prepack` that builds it.
///    The last two are what keep a "publishable" package from shipping its
///    own test suite: `sdks/stripe-compat` has no build, no `main` and no
///    `files`, so `pnpm pack` puts five `*.compat.test.ts` files and a
///    `vitest.config.ts` in the tarball — which is why it stays private.
/// 2. **A private manifest under `sdks/` may not carry `publishConfig`.** A
///    package that cannot be published does not get to look ready; the flag
///    would be read as "one word away from shipping" by the next person, and
///    for `sdks/stripe-compat` that word is the only thing preventing a
///    tarball of tests.
/// 3. **No retired name outside [`NPM_RETIRED_NAME_ALLOWED`].**
///
/// # What it does not check
///
/// That `dist/` exists — it is gitignored, and a gate that needed a build
/// would fail on a clean checkout for a reason that is not its subject.
/// `cargo xtask lint-web` and CI's `web` job build it; `pnpm pack` in each SDK
/// directory is what proves the tarball, and the listings are in
/// `docs/plans/exp7-notes/opus-review.md`. Nor does it check the registry:
/// that needs the network, which is `verify-citations`' exception and not
/// this one's.
///
/// Fields are matched as **text**, like the other `verify-*` commands and for
/// the same reason (`.xtask` takes no JSON dependency): a top-level key is a
/// line whose first non-space characters are `"key"`. A manifest that
/// reformatted its top level onto one line would be read as having none of
/// them and would fail loudly rather than pass quietly.
fn verify_npm_scope(root: &Path) -> Result<(), String> {
    let tracked = tracked_paths(root)?;
    let mut problems = Vec::new();
    let mut publishable = Vec::new();
    let mut private_sdk = 0usize;

    for path in tracked.iter().filter(|p| p.ends_with("package.json")) {
        let text = fs::read_to_string(root.join(path)).map_err(|e| format!("{path}: {e}"))?;
        let name = json_top_level_string(&text, "name").unwrap_or("<no name field>");

        if !path.starts_with("sdks/") {
            // The publishable scope is reserved for `sdks/`, published or
            // not. A workspace app or internal library wearing it would read
            // as something a merchant can install.
            if name.starts_with(NPM_PUBLISHABLE_PREFIX) {
                problems.push(format!(
                    "{path}: `{name}` is not under `sdks/`, so it must not use the `{NPM_PUBLISHABLE_PREFIX}` scope — that scope names the SDKs a merchant installs"
                ));
            }
            continue;
        }

        if json_top_level_is_true(&text, "private") {
            private_sdk += 1;
            if json_has_top_level_key(&text, "publishConfig") {
                problems.push(format!(
                    "{path}: `{name}` is `\"private\": true` but declares `publishConfig` — a package that cannot be published must not advertise that it is ready to be"
                ));
            }
            continue;
        }

        publishable.push(format!("{name} ({path})"));

        if !name.starts_with(NPM_PUBLISHABLE_PREFIX) {
            problems.push(format!(
                "{path}: publishable package `{name}` is not named under `{NPM_PUBLISHABLE_PREFIX}`"
            ));
        }
        match json_nested_string(&text, "publishConfig", "access") {
            Some("public") => {}
            Some(other) => problems.push(format!(
                "{path}: `{name}` declares `publishConfig.access: \"{other}\"`; a scoped package must say \"public\" or `npm publish` fails"
            )),
            None => problems.push(format!(
                "{path}: `{name}` has no `publishConfig.access` — a scoped package defaults to `restricted`, and publishing one fails"
            )),
        }
        if !text.contains("github.com/vaam-apps/vpay") {
            problems.push(format!(
                "{path}: `{name}` has no `repository`/`homepage` naming github.com/vaam-apps/vpay"
            ));
        }
        if !json_has_top_level_key(&text, "license") {
            problems.push(format!(
                "{path}: `{name}` has no `license` field, so the registry would show it as UNLICENSED"
            ));
        }
        if !json_has_top_level_key(&text, "files") {
            problems.push(format!(
                "{path}: `{name}` has no `files` allowlist, so `npm pack` would ship its sources and its tests"
            ));
        } else if !text.contains("\"dist\"") {
            problems.push(format!(
                "{path}: `{name}`'s `files` does not name `dist`, so the tarball would carry no build output"
            ));
        }
        // `dist/` is gitignored, so a clone that has never built ships a
        // tarball of README and LICENSE with `main` pointing at nothing.
        // Measured 2026-09-05: with `dist/` absent, `pnpm pack` produced a
        // 15 kB `@vaam-apps/vpay-sdk` tarball containing four files, none of
        // them JavaScript. `prepack` is what closes that, and npm and pnpm
        // both run it for `pack` and for `publish`.
        match json_nested_string(&text, "scripts", "prepack") {
            Some(script) if script.contains("build") => {}
            Some(script) => problems.push(format!(
                "{path}: `{name}`'s `prepack` is `{script}`, which does not build — `dist/` is gitignored, so a tarball made without a build ships no JavaScript"
            )),
            None => problems.push(format!(
                "{path}: `{name}` has no `prepack` script — `dist/` is gitignored, so `npm publish` from a clean clone would ship a tarball whose `main` resolves to nothing"
            )),
        }
        let entry = json_top_level_string(&text, "main");
        if !entry.is_some_and(|m| m.contains("dist/")) {
            problems.push(format!(
                "{path}: `{name}`'s `main` does not point into `dist/`, so an installer would resolve nothing"
            ));
        }
    }

    let mut retired = Vec::new();
    for path in &tracked {
        if NPM_RETIRED_NAME_ALLOWED
            .iter()
            .any(|allowed| path.starts_with(allowed))
        {
            continue;
        }
        let Ok(text) = fs::read_to_string(root.join(path)) else {
            continue; // Not UTF-8: a binary blob cannot name a package.
        };
        for (line_no, line) in text.lines().enumerate() {
            for needle in NPM_RETIRED_NAMES {
                if line.contains(needle) {
                    retired.push(format!("{path}:{}: {needle}", line_no + 1));
                }
            }
        }
    }
    if !retired.is_empty() {
        problems.push(format!(
            "{} occurrence(s) of a retired package name outside the documents that record history:\n      {}",
            retired.len(),
            retired.join("\n      ")
        ));
    }

    if !problems.is_empty() {
        return Err(format!(
            "{} npm packaging problem(s):\n  - {}",
            problems.len(),
            problems.join("\n  - ")
        ));
    }

    println!(
        "verify-npm-scope: ok — {} publishable package(s) under sdks/ ({}), {private_sdk} private one(s) declaring no publishConfig, and no retired package name outside docs/plans, docs/adr, docs/status.md and docs/status/",
        publishable.len(),
        publishable.join(", ")
    );
    Ok(())
}

/// The file that holds the compiler version, and the file CI reads it out of.
///
/// `.github/workflows/ci.yml` and `docs.yml` extract `channel` from here with
/// `sed -n 's/^channel = "\(.*\)"/\1/p'`; [`toolchain_channel`] reads it the
/// same way on purpose, so this gate cannot pass on a spelling CI would parse
/// as empty.
const TOOLCHAIN_FILE: &str = "rust-toolchain.toml";

/// The one file in this repository that names a compiler version and *cannot*
/// read [`TOOLCHAIN_FILE`]: a `FROM` line is resolved before anything in the
/// build context exists.
const TOOLCHAIN_IMAGE_FILE: &str = "backends/Dockerfile";

/// The other Dockerfiles that compile Rust, held to the same pin. The shop's
/// `sealer` stage builds `sdks/rust/wasm` (the Node SDK's signing module), and a
/// second compiler for the same bytes is the drift this gate exists for.
const TOOLCHAIN_OTHER_IMAGE_FILES: [&str; 1] = ["examples/shop/Dockerfile"];

/// The directory where migration files are stored.
const MIGRATIONS_DIR: &str = "backends/migrations";

/// The manifest file that lists the SHA256 hashes of all migration files.
/// Applied migrations are immutable; a changed hash means the file was edited
/// after it shipped, and every database that applied the original fails boot.
const MIGRATIONS_MANIFEST: &str = "backends/migrations/MANIFEST.sha256";

/// `backends/Dockerfile`'s builder image is the compiler `rust-toolchain.toml`
/// pins, and nothing else.
///
/// # Why this is a gate and not a comment
///
/// `rust-toolchain.toml`'s header has said "bump both together" since
/// 2026-09-02, and until this gate existed that sentence *was* the mechanism:
/// nothing in `cargo xtask ci` reads the Dockerfile, and nothing in the image build
/// reads the toolchain file. Measured on 2026-09-05, on the branch that moved
/// the pin 1.95.0 -> 1.98.0: with `channel = "1.98.0"` and the `FROM` line
/// left at `rust:1.95.0-alpine3.22`, `cargo xtask verify` and `cargo xtask fmt-check` both
/// exited 0 and no other recipe in `cargo xtask ci` reads either file. The two
/// compilers would have differed for as long as nobody built the image, and
/// the first symptom would be a release binary built by a compiler no local
/// run and no CI job had ever used.
///
/// That is the failure `ci.yml` already names for a different pin — "a pin
/// written in two files is a pin that drifts, and the drift is silent". This
/// makes this one loud.
///
/// # What it checks
///
/// Every `FROM <image>` **instruction** in [`TOOLCHAIN_IMAGE_FILE`] whose
/// image is `rust:<tag>` must carry the channel as the version part of that
/// tag: `rust:1.98.0-alpine3.22` against `channel = "1.98.0"`. The rest of
/// the tag — the Alpine base — is deliberately not this gate's business; it
/// moves for its own reasons and with its own evidence, which is exactly what
/// the Dockerfile header records about `alpine3.23`.
///
/// There is one such line today (`chef`; `planner` and `builder` are both
/// `FROM chef`, so one literal covers all three stages). The loop is over all
/// of them anyway: the point of the check is the day someone writes a second.
///
/// **A Dockerfile with no `FROM rust:` line at all fails.** A gate that
/// silently checks nothing is the shape `check-schema`'s own comment warns
/// about — an emptied schema type-checks vacuously. If the builder stops
/// being a `rust:` image, this check has to be rewritten rather than quietly
/// satisfied.
///
/// # What it does not check
///
/// * **Comments.** The Dockerfile header names `rust:1.98.0-alpine3.23`
///   precisely to record a tag that exists and was deliberately *not* taken;
///   reading prose would fail on the sentence explaining the decision.
/// * **That the tag exists upstream.** That needs the network —
///   `verify-citations`' exception, not this one's — and the image build
///   proves it for real.
/// * **`Cargo.toml`'s `rust-version`.** It is a floor derived from the
///   dependency graph, not a second copy of this number, and both
///   `rust-toolchain.toml` and `Cargo.toml` explain at length why the two are
///   different things.
fn verify_toolchain(root: &Path) -> Result<(), String> {
    let toolchain = fs::read_to_string(root.join(TOOLCHAIN_FILE))
        .map_err(|e| format!("{TOOLCHAIN_FILE}: {e}"))?;
    let channel = toolchain_channel(&toolchain).ok_or_else(|| {
        format!(
            "{TOOLCHAIN_FILE}: no line of the form `channel = \"...\"`. CI reads this file with `sed -n 's/^channel = \"\\(.*\\)\"/\\1/p'` and would hand `dtolnay/rust-toolchain` an empty version"
        )
    })?;

    let mut problems = Vec::new();
    let mut agreed = Vec::new();
    let files = std::iter::once(TOOLCHAIN_IMAGE_FILE).chain(TOOLCHAIN_OTHER_IMAGE_FILES);
    for file in files {
        let dockerfile = fs::read_to_string(root.join(file)).map_err(|e| format!("{file}: {e}"))?;
        let images = rust_from_instructions(&dockerfile);
        if images.is_empty() {
            return Err(format!(
                "{file}: no `FROM rust:<version>-...` instruction. This check exists to keep that line and {TOOLCHAIN_FILE}'s `channel` identical; with no such line it checks nothing, which is worse than not existing. If the builder image is no longer a `rust:` image, rewrite this check for whatever names the compiler now"
            ));
        }
        for (line_no, tag) in &images {
            let version = tag.split('-').next().unwrap_or(tag);
            if version == channel {
                agreed.push(format!("{file}: rust:{tag}"));
            } else {
                problems.push(format!(
                    "{file}:{line_no}: `FROM rust:{tag}` builds with {version}, but {TOOLCHAIN_FILE} pins `channel = \"{channel}\"` — every Rust job in CI reads that file, so this image would be the one thing in the repository compiled by a different compiler"
                ));
            }
        }
    }
    if !problems.is_empty() {
        return Err(format!(
            "{} toolchain pin(s) out of step:\n  - {}",
            problems.len(),
            problems.join("\n  - ")
        ));
    }

    println!(
        "verify-toolchain: ok — {TOOLCHAIN_FILE} pins {channel} and all {} `FROM rust:` instruction(s) in {} Dockerfile(s) name it ({})",
        agreed.len(),
        1 + TOOLCHAIN_OTHER_IMAGE_FILES.len(),
        agreed.join(", ")
    );
    Ok(())
}

/// Migration files are immutable: an applied migration cannot be edited.
///
/// `sqlx::migrate!` stores a SHA-384 of each migration file's whole bytes,
/// comments included, in `_sqlx_migrations.checksum`, and refuses to boot when
/// a file no longer hashes to what the database recorded. So editing a file
/// that has shipped is not a style question — it bricks every database that
/// applied the original, and the only fix is a hand-written `UPDATE` against
/// the migrator's own bookkeeping table. Issue #76 is the one that happened:
/// the `@vpay` -> `@vaam-apps` npm rename rewrote a *comment* inside
/// `0028_create-checkout-sessions.sql` after it shipped, and every stack
/// brought up before it exited 78 on the next boot.
///
/// This gate is the thing that would have caught that rename, and it catches
/// it at the level a reviewer can act on — a diff, not a production boot:
///
/// 1. every migration file's SHA-256 matches its line in the manifest,
/// 2. no migration file exists that the manifest does not list,
/// 3. no manifest line names a file that does not exist.
///
/// # What this gate does NOT stop
///
/// A contributor who edits a migration *and* hand-edits its manifest line
/// passes. That is by construction and cannot be fixed by hashing harder — a
/// manifest whose own hash is checked has to pin that hash somewhere, and
/// whoever can edit two files can edit three. What the manifest buys is that
/// the edit becomes **visible in the diff**: a one-line change to
/// `MANIFEST.sha256` is exactly the thing review is for, where a comment
/// reflowed inside a 292-line `.sql` file is not. `cargo xtask migrations-manifest`
/// refuses to rewrite an existing line for the same reason, so the honest
/// path never produces that diff by accident.
///
/// # Why only `*.sql`
///
/// `sqlx::migrate!` reads `*.sql` at the top level of the directory and
/// nothing else, so a `README.md` sitting beside them is not a migration and
/// no database ever hashed it. An earlier draft of this gate hashed every
/// file in the directory, which made `backends/migrations/README.md`
/// unaddable: the gate demanded a manifest line for it and
/// `cargo xtask migrations-manifest` — which globs `*.sql`, as it must — would never
/// write one.
fn verify_migrations(root: &Path) -> Result<(), String> {
    let manifest_path = root.join(MIGRATIONS_MANIFEST);
    let manifest_text =
        fs::read_to_string(&manifest_path).map_err(|e| format!("{MIGRATIONS_MANIFEST}: {e}"))?;

    let migrations_dir = root.join(MIGRATIONS_DIR);
    let entries = fs::read_dir(&migrations_dir)
        .map_err(|e| format!("{MIGRATIONS_DIR}: cannot read directory: {e}"))?;

    let mut on_disk = BTreeMap::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("{MIGRATIONS_DIR}: cannot read entry: {e}"))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.ends_with(".sql") {
            continue;
        }
        // Bytes, not text: the checksum sqlx stores is over the file as it
        // sits on disk, so a CRLF checkout is a different migration from an
        // LF one and this gate must say so rather than normalise it away.
        let bytes =
            fs::read(&path).map_err(|e| format!("{MIGRATIONS_DIR}/{name}: cannot read: {e}"))?;
        on_disk.insert(name.to_string(), sha256(&bytes));
    }

    match check_migrations(&manifest_text, &on_disk) {
        Ok(counted) => {
            println!(
                "verify-migrations: ok — {counted} migration file(s) in {MIGRATIONS_DIR}/ all \
                 match their entries in {MIGRATIONS_MANIFEST}"
            );
            Ok(())
        }
        Err(problems) => Err(format!(
            "migrations not immutable:\n  - {}",
            problems.join("\n  - ")
        )),
    }
}

/// The whole of [`verify_migrations`]' judgement, with no filesystem in it, so
/// every way it can fail is a unit test rather than a manual mutation someone
/// ran once.
///
/// `on_disk` maps a migration file's name to the SHA-256 of its bytes. Returns
/// the number of migrations checked, or every problem found — all of them, so
/// a contributor who has drifted three files is told about three.
fn check_migrations(
    manifest_text: &str,
    on_disk: &BTreeMap<String, String>,
) -> Result<usize, Vec<String>> {
    let mut problems = Vec::new();
    let mut listed: BTreeMap<String, String> = BTreeMap::new();

    for (number, line) in manifest_text.lines().enumerate() {
        let number = number + 1;
        // Blank lines and `#` comments carry the rule itself at the top of the
        // manifest — the first place a contributor adding a migration looks.
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let Some((hash, filename)) = line.split_once("  ") else {
            problems.push(format!(
                "{MIGRATIONS_MANIFEST}:{number}: malformed line \
                 (expected '<sha256>  <filename>'): {line}"
            ));
            continue;
        };
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            problems.push(format!(
                "{MIGRATIONS_MANIFEST}:{number}: {filename} has an invalid hash \
                 (expected 64 hex characters): {hash}"
            ));
            continue;
        }
        // A second line for the same file is not harmless: a `BTreeMap` insert
        // silently keeps the last one, so a stale line above a fresh one would
        // pass while the manifest recorded two different truths.
        if listed
            .insert(filename.to_string(), hash.to_string())
            .is_some()
        {
            problems.push(format!(
                "{MIGRATIONS_MANIFEST}:{number}: {filename} is listed more than once"
            ));
        }
    }

    for (filename, actual) in on_disk {
        match listed.get(filename) {
            Some(expected) if expected == actual => {}
            Some(_) => problems.push(format!(
                "{MIGRATIONS_DIR}/{filename}: file has been edited (its SHA-256 no longer \
                 matches {MIGRATIONS_MANIFEST}). Applied migrations are immutable: every \
                 database that applied the original refuses to boot once the bytes change \
                 (issue #76). Revert this file and write a NEW migration that corrects it — \
                 see docs/runbooks/migrations.md."
            )),
            None => problems.push(format!(
                "{MIGRATIONS_DIR}/{filename}: file exists but is not in \
                 {MIGRATIONS_MANIFEST} — run `cargo xtask migrations-manifest`, or add this line \
                 by hand:\n      {actual}  {filename}"
            )),
        }
    }

    for filename in listed.keys() {
        if !on_disk.contains_key(filename) {
            problems.push(format!(
                "{MIGRATIONS_MANIFEST}: lists {filename}, which does not exist in \
                 {MIGRATIONS_DIR}/. A migration that has shipped is never deleted; if it \
                 never shipped, drop its manifest line in the same commit."
            ));
        }
    }

    if problems.is_empty() {
        Ok(on_disk.len())
    } else {
        Err(problems)
    }
}

// ---------------------------------------------------------------------------
// verify-doc-counts
// ---------------------------------------------------------------------------

/// The opening of the marker that binds a number in prose to something this
/// gate can count: `<!-- count:KIND ARG… -->`.
const COUNT_MARKER_OPEN: &str = "<!-- count:";

/// The `verify` recipe's one dependency that is a report rather than a gate.
/// `count:verify-gates` subtracts it, because the recipe's own echo does.
const COUNT_ADVISORY_REPORT: &str = "verify-docs";

/// Every `KIND` this gate understands, in the order the error message lists
/// them. An unknown kind is a **failure**, so this array is the whole
/// vocabulary and adding a marker means adding a measurer.
const COUNT_KINDS: [&str; 6] = [
    "dir-entries",
    "env-vars",
    "files-with-suffix",
    "pub-async-fn",
    "tokio-tests",
    "verify-gates",
];

/// Directory *names* this gate never descends into, at any depth.
const DOC_COUNT_SKIPPED_NAMES: [&str; 3] = ["node_modules", "target", ".git"];

/// Directories this gate never descends into, named by their path from the
/// repository root.
///
/// `docs/plans/` and `docs/status/verification/` are frozen dated records. A
/// number that was true on the day it was written is *correct* there, and a
/// gate that re-measured it would demand the archive be falsified to stay
/// green. `.claude/worktrees/` holds full second checkouts of this repository
/// — the trap [`cargo_manifests`] documents, and the reason `.prettierignore`
/// names it too.
const DOC_COUNT_SKIPPED_PATHS: [&str; 3] = [
    "docs/plans",
    "docs/status/verification",
    ".claude/worktrees",
];

/// What one `<!-- count:… -->` occurrence turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
enum MarkerScan {
    /// A well-formed marker.
    Marker(CountMarker),
    /// `<!-- count:` with no `-->` after it **on the same line**. This is a
    /// failure rather than a non-marker: the same-line rule is the whole of
    /// how a marker stays attached to its number, so a marker that straddles
    /// a line break must be said out loud, not quietly ignored.
    Unterminated { line: usize },
}

/// One `<!-- count:KIND ARG… -->` marker and the number it guards.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CountMarker {
    /// 1-based, so the message is a line a human can jump to.
    line: usize,
    /// The word after `count:`. Empty when the marker carried nothing, which
    /// reports as an unknown kind rather than as a skip.
    kind: String,
    args: Vec<String>,
    /// The last run of ASCII digits before the marker on its own line.
    /// `None` is a failure: a marker guarding no number checks nothing.
    cited: Option<usize>,
}

/// A measurement, and the command a human can run to see it for themselves.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Measured {
    value: usize,
    how: String,
}

/// Every `<!-- count:… -->` occurrence in `text`, with the number each guards.
///
/// Pure, so every way a marker can be malformed is a unit test rather than a
/// mutation of a real document somebody ran once.
fn count_markers(text: &str) -> Vec<MarkerScan> {
    let mut out = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        let mut from = 0usize;
        while let Some(offset) = line[from..].find(COUNT_MARKER_OPEN) {
            let open = from + offset;
            let body_start = open + COUNT_MARKER_OPEN.len();
            let Some(close) = line[body_start..].find("-->") else {
                out.push(MarkerScan::Unterminated { line: number });
                break;
            };
            let mut words = line[body_start..body_start + close].split_whitespace();
            out.push(MarkerScan::Marker(CountMarker {
                line: number,
                kind: words.next().unwrap_or_default().to_owned(),
                args: words.map(str::to_owned).collect(),
                cited: cited_number(&line[..open]),
            }));
            from = body_start + close + "-->".len();
        }
    }
    out
}

/// The last run of ASCII digits in `before`, which is the number the marker
/// that follows it guards.
///
/// Reading the *last* run rather than the first is what lets the marker sit
/// directly behind its number in a sentence that already contains others:
/// `**27 cases** <!-- … -->` and `` `27` <!-- … -->`` and `(27) <!-- … -->`
/// all read 27, because every character between the digits and the marker is
/// markdown punctuation this ignores. It is also why the canonical placement
/// is *immediately after* the number rather than at the end of the line —
/// a line ending `re-measured 2026-09-20 <!-- … -->` would otherwise guard
/// `20`.
fn cited_number(before: &str) -> Option<usize> {
    // Everything after the last digit is markdown punctuation — `**`, a
    // backtick, a bracket, a space — and is dropped before the run is read.
    let through_last_digit = before.trim_end_matches(|c: char| !c.is_ascii_digit());
    let digits = through_last_digit
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .count();
    through_last_digit
        .get(through_last_digit.len().checked_sub(digits)?..)?
        .parse()
        .ok()
}

/// Every distinct `${UPPER_SNAKE_CASE}` reference in `text`, ignoring whole-
/// line `#` comments.
///
/// The comment rule is not cosmetic. `config/application.yml` tells its reader
/// to "write every credential as a `${VAR}` placeholder" — four times, in
/// comments — and a counter that read those would say eleven where the
/// deployment must supply ten. Comments never reach the resolver either: it
/// runs over the parsed YAML, by which point they are gone.
fn env_var_references(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in text.lines() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        let mut at = 0usize;
        while let Some(offset) = line[at..].find("${") {
            let open = at + offset + 2;
            let Some(close) = line[open..].find('}') else {
                break;
            };
            let name = &line[open..open + close];
            let upper_snake = name.bytes().next().is_some_and(|b| b.is_ascii_uppercase())
                && name
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
            if upper_snake {
                out.insert(name.to_owned());
            }
            at = open + close + 1;
        }
    }
    out
}

/// How many gates `cargo xtask verify` runs, which is the number this
/// repository has got wrong more often than any other.
///
/// The list in `tasks::VERIFY_GATES` is the authority — every prose count in
/// the tree is a description of it — so this reads that list rather than a
/// number kept beside it, and subtracts `verify-docs` exactly as the job's own
/// closing line does.
fn verify_gate_count(gates: &[&str]) -> Result<usize, String> {
    let count = gates
        .iter()
        .filter(|gate| **gate != COUNT_ADVISORY_REPORT)
        .count();
    if count == 0 {
        return Err(
            "the `verify` job lists no gate at all (only `verify-docs`, or nothing). \
             `count:verify-gates` would report 0 and every document citing it would have to say \
             0 to stay green, which is a gate agreeing with a repository that checks nothing"
                .to_owned(),
        );
    }
    Ok(count)
}

/// What `KIND ARG…` measures on this tree, or why it cannot be measured.
///
/// The `Err` arm carries the whole sentence a contributor reads, because the
/// four ways a marker can be unmeasurable — unknown kind, wrong arity, absent
/// path, unreadable recipe — need four different repairs.
fn measure_count(root: &Path, kind: &str, args: &[String]) -> Result<Measured, String> {
    match kind {
        "tokio-tests" => {
            let [path] = count_args(kind, args, "a path to a Rust test file")?;
            let text = count_read(root, path)?;
            Ok(Measured {
                value: text
                    .lines()
                    .filter(|line| line.trim_start().starts_with("#[tokio::test]"))
                    .count(),
                how: format!("grep -c '^[[:space:]]*#\\[tokio::test\\]' {path}"),
            })
        }
        "files-with-suffix" => {
            let [dir, suffix] = count_args(kind, args, "a directory and a filename suffix")?;
            let mut value = 0usize;
            for entry in count_read_dir(root, dir)? {
                let entry = entry.map_err(|e| format!("{dir}: cannot read an entry: {e}"))?;
                let is_file = entry.path().is_file();
                if is_file && entry.file_name().to_string_lossy().ends_with(suffix) {
                    value += 1;
                }
            }
            Ok(Measured {
                value,
                how: format!("ls {dir}/*{suffix} | wc -l"),
            })
        }
        "env-vars" => {
            let [path] = count_args(kind, args, "a path to a configuration file")?;
            let text = count_read(root, path)?;
            Ok(Measured {
                value: env_var_references(&text).len(),
                how: format!(
                    "grep -v '^[[:space:]]*#' {path} | grep -o '\\${{[A-Z][A-Z0-9_]*}}' | sort -u | wc -l"
                ),
            })
        }
        "pub-async-fn" => {
            let [path] = count_args(kind, args, "a path to a Rust source file")?;
            let text = count_read(root, path)?;
            Ok(Measured {
                value: text.matches("pub async fn").count(),
                how: format!("grep -o 'pub async fn' {path} | wc -l"),
            })
        }
        "dir-entries" => {
            let [dir] = count_args(kind, args, "a directory")?;
            let mut value = 0usize;
            for entry in count_read_dir(root, dir)? {
                let entry = entry.map_err(|e| format!("{dir}: cannot read an entry: {e}"))?;
                if entry.path().is_dir() {
                    value += 1;
                }
            }
            Ok(Measured {
                value,
                how: format!("find {dir} -mindepth 1 -maxdepth 1 -type d | wc -l"),
            })
        }
        "verify-gates" => {
            let [] = count_args(kind, args, "nothing — the gate list is the argument")?;
            Ok(Measured {
                value: verify_gate_count(tasks::VERIFY_GATES)?,
                how: "the VERIFY_GATES list in .xtask/src/tasks/dev.rs".to_owned(),
            })
        }
        other => Err(format!(
            "unknown count kind `{other}`. The kinds are: {}. A gate that skipped a marker it \
             did not understand would print success for a number nothing measured, so this is a \
             failure and not a warning: add a measurer for `{other}` to `measure_count`, or use \
             a kind that already exists",
            COUNT_KINDS.join(", ")
        )),
    }
}

/// `args` as a fixed-size array when there are exactly `N` of them, or the
/// sentence explaining what this kind wanted.
///
/// The array is what lets each measurer destructure its arguments by name
/// (`let [dir, suffix] = …`) instead of indexing, which this workspace's
/// `clippy::indexing_slicing` deny would refuse anyway — and which would be a
/// panic waiting for the first marker written with too few arguments.
fn count_args<'a, const N: usize>(
    kind: &str,
    args: &'a [String],
    wanted: &str,
) -> Result<[&'a str; N], String> {
    if args.len() != N {
        return Err(format!(
            "`count:{kind}` takes {N} argument(s) — {wanted} — and was given {}: `{}`",
            args.len(),
            args.join("` `")
        ));
    }
    let mut out = [""; N];
    for (slot, arg) in out.iter_mut().zip(args) {
        *slot = arg.as_str();
    }
    Ok(out)
}

/// A file a marker names, or why the number on that line can no longer be
/// confirmed.
fn count_read(root: &Path, rel: &str) -> Result<String, String> {
    fs::read_to_string(root.join(rel)).map_err(|e| {
        format!(
            "`{rel}` cannot be read ({e}). The number this line states was measured from that \
             file, so nothing can confirm it any more: point the marker at whatever replaced \
             the file, or delete the claim together with its marker"
        )
    })
}

/// A directory a marker names, with the same failure as [`count_read`].
fn count_read_dir(root: &Path, rel: &str) -> Result<fs::ReadDir, String> {
    fs::read_dir(root.join(rel)).map_err(|e| {
        format!(
            "`{rel}` cannot be read as a directory ({e}). The number this line states was \
             measured from its contents, so nothing can confirm it any more: point the marker \
             at whatever replaced the directory, or delete the claim together with its marker"
        )
    })
}

/// Every markdown file this gate reads, as repository-relative paths with `/`
/// separators, sorted so the report is stable.
fn doc_count_files(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    collect_doc_count_files(root, "", &mut out);
    out.sort();
    out
}

fn collect_doc_count_files(dir: &Path, prefix: &str, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if entry.path().is_dir() {
            if DOC_COUNT_SKIPPED_NAMES.contains(&name.as_str())
                || DOC_COUNT_SKIPPED_PATHS.contains(&rel.as_str())
            {
                continue;
            }
            collect_doc_count_files(&entry.path(), &rel, out);
        } else if name.ends_with(".md") {
            out.push(rel);
        }
    }
}

/// Fail unless every number a document marks as countable still equals what
/// this tree counts.
///
/// # Why this exists
///
/// A documentation survey on 2026-09-20 found 35 checkably-false claims in the
/// live docs, and **thirteen of them were a number that was right when
/// somebody measured it and drifted afterwards** — test-case counts, the
/// migration count, the environment-variable count, an SDK method count, and
/// the gate tally itself. Not one of the 35 was a claim a gate reads. Every
/// *gated* claim came through the same survey clean: `verify-serde` parses
/// ADR-0016's exemption table, `verify-sdk-parity` resolves 662 test
/// citations, and neither produced a single finding. The difference is not
/// that prose is written less carefully than a table; it is that nothing
/// re-reads prose. This gate is the smallest thing that makes a number in a
/// sentence as re-read as a row in a matrix.
///
/// The gate tally is the sharpest case and the reason the `verify-gates`
/// measurer exists. `cargo xtask verify`'s own count has read "three", "ten",
/// "thirteen" and "fourteen" at different times and was wrong for days on
/// every move — including the move this gate itself makes, from fourteen to
/// fifteen. So the measurer reads the `verify:` recipe line rather than any
/// list kept beside it, and subtracts `verify-docs` exactly as the recipe's
/// own echo does.
///
/// # The marker
///
/// A count is protected by an HTML comment on the **same line** as its digits:
///
/// ```markdown
/// **27 cases** <!-- count:tokio-tests backends/tests/integration/tests/staff_sign_in.rs -->
/// ```
///
/// Same line is load-bearing, and it is safe because `.prettierrc.json` sets
/// `proseWrap: "preserve"`: prettier does not reflow prose here, so a marker
/// cannot be split from the number it guards by a formatter. The guarded
/// number is the **last** run of digits before the marker on that line
/// ([`cited_number`]), so the canonical placement is immediately after the
/// number — `**27**`, `` `27` `` and `(27)` all read as 27, but a marker
/// parked at the end of a line ending `re-measured 2026-09-20` would guard
/// `20`.
///
/// # What this deliberately does not check
///
/// * **Numbers written as words.** "Fourteen gates" is invisible to this gate;
///   a document that wants its count protected has to switch to digits. That
///   is a real cost in a repository whose prose spells numbers out, and it is
///   the trade: a word-to-number parser would be a second thing that can be
///   wrong, and an English-language one at that.
/// * **Counts in the frozen archives.** `docs/plans/` and
///   `docs/status/verification/` are dated records. A number that was true on
///   the day it was written is correct there even once the tree has moved, and
///   gating them would demand the archive be falsified to keep the build
///   green.
/// * **The the xtask jobs' own echo string.** `count:verify-gates` reads the
///   `verify:` dependency list; the sentence the recipe echoes afterwards is
///   prose in a file this gate does not scan (it reads `*.md` only). The two
///   still have to be changed together by hand.
///
/// # Every way it fails, all hard
///
/// A measured value that differs from the cited one; a kind no measurer
/// knows; a path or directory that has gone; a marker with no digits before
/// it; the wrong number of arguments for a kind; and **finding no marker at
/// all**, which means the gate is wired into `cargo xtask verify` and protecting
/// nothing — the documentation failure it exists to prevent, committed by the
/// gate itself.
fn verify_doc_counts(root: &Path) -> Result<(), String> {
    let files = doc_count_files(root);
    let mut problems = Vec::new();
    let mut checked = 0usize;
    let mut annotated = 0usize;

    for rel in &files {
        let text = match fs::read_to_string(root.join(rel)) {
            Ok(text) => text,
            Err(e) => {
                problems.push(format!("{rel}: cannot read: {e}"));
                continue;
            }
        };
        let scans = count_markers(&text);
        if scans.is_empty() {
            continue;
        }
        annotated += 1;
        for scan in scans {
            let marker = match scan {
                MarkerScan::Unterminated { line } => {
                    problems.push(format!(
                        "{rel}:{line}: `<!-- count:` with no `-->` on the same line. A marker \
                         must open and close on the line carrying the digits it guards — that \
                         is the whole mechanism keeping the two attached — so this one guards \
                         nothing and is refused rather than skipped"
                    ));
                    continue;
                }
                MarkerScan::Marker(marker) => marker,
            };
            let measured = match measure_count(root, &marker.kind, &marker.args) {
                Ok(measured) => measured,
                Err(why) => {
                    problems.push(format!("{rel}:{}: {why}", marker.line));
                    continue;
                }
            };
            let Some(cited) = marker.cited else {
                problems.push(format!(
                    "{rel}:{}: `count:{}` guards no number — there is no digit before it on \
                     this line. Move the marker onto the line that carries the figure, \
                     immediately after it, and write the figure in digits: a count spelled out \
                     in words cannot be checked. It measures {} today (`{}`)",
                    marker.line, marker.kind, measured.value, measured.how
                ));
                continue;
            };
            if cited == measured.value {
                checked += 1;
                continue;
            }
            problems.push(format!(
                "{rel}:{}: this line says {cited}, but `count:{}{}` measures {}. A reader sizes \
                 their expectations by the number in the sentence, and this one stopped being \
                 true without anything going red — which is the whole reason the marker is \
                 there. Run `{}` to see it, then write {} here; do not delete the marker",
                marker.line,
                marker.kind,
                if marker.args.is_empty() {
                    String::new()
                } else {
                    format!(" {}", marker.args.join(" "))
                },
                measured.value,
                measured.how,
                measured.value
            ));
        }
    }

    if !problems.is_empty() {
        return Err(format!(
            "{} documented count(s) no longer measure what they claim:\n  - {}",
            problems.len(),
            problems.join("\n  - ")
        ));
    }
    if checked == 0 {
        return Err(format!(
            "no `<!-- count:KIND ARG… -->` marker in any of the {} markdown file(s) this gate \
             reads. It is wired into `cargo xtask verify` and protecting nothing, which is exactly the \
             failure it exists to catch in the documentation: a check that passes because it \
             checked nothing. Annotate a count — `docs/status.md`'s gate tally is the one this \
             gate was built for — or take it out of the `verify` recipe",
            files.len()
        ));
    }

    println!(
        "verify-doc-counts: ok — {checked} documented count(s) in {annotated} of {} markdown \
         file(s) agree with what this tree measures",
        files.len()
    );
    Ok(())
}

/// The personal-data inventory (issue #144, ADR-0020, RFC-0002).
const PRIVACY_INVENTORY: &str = "schemas/privacy-inventory.yaml";

/// The closed vocabulary an element's `control` may carry. `verify-privacy-inventory`
/// refuses a value outside it, so a typo like `redcat` cannot silently classify a
/// column as protected when it is not.
const PRIVACY_CONTROL_VOCAB: [&str; 3] = ["redact", "none", "forbid"];

/// The closed vocabulary an element's `subject` may carry.
const PRIVACY_SUBJECT_VOCAB: [&str; 5] = ["payer", "staff", "merchant", "none", "system"];

/// Fail unless every database column the migrations create is classified in
/// `schemas/privacy-inventory.yaml` and every inventory element copy names a
/// live column — issue #144's drift gate, plus element-field and non-database-
/// surface validation.
///
/// The authoritative DB surface is the migrations, not `schemas/vpay.cstack`:
/// that schema deliberately models less than the whole database (ADR-0020,
/// RFC-0002 PR 2). So this gate derives the surface from the migrations
/// itself, so a privacy-relevant column cannot land silently and a stale
/// inventory row cannot survive the column it named.
fn verify_privacy_inventory(root: &Path) -> Result<(), String> {
    let inv_path = root.join(PRIVACY_INVENTORY);
    let inv_text = fs::read_to_string(&inv_path)
        .map_err(|e| format!("{PRIVACY_INVENTORY}: {e} (the inventory is mandatory)"))?;
    let inventory: PrivacyInventory =
        serde_yaml_ng::from_str(&inv_text).map_err(|e| format!("{PRIVACY_INVENTORY}: {e}"))?;
    if inventory.version != 1 {
        return Err(format!(
            "{PRIVACY_INVENTORY}: unsupported version {} (this gate reads version 1)",
            inventory.version
        ));
    }

    let mut problems = Vec::new();

    // The columns the inventory classifies, by (table, column), and the set of
    // element names (to catch a non-database surface id colliding with one).
    let mut classified: BTreeSet<(String, String)> = BTreeSet::new();
    let mut element_names: BTreeSet<String> = BTreeSet::new();
    for (name, el) in &inventory.elements {
        element_names.insert(name.clone());
        for copy in &el.copies {
            match copy.kind.as_str() {
                "column" => {
                    let (Some(table), Some(column)) =
                        (copy.table.as_deref(), copy.column.as_deref())
                    else {
                        problems.push(format!(
                            "{PRIVACY_INVENTORY}: element `{name}` has a `column` copy without \
                             table and/or column"
                        ));
                        continue;
                    };
                    classified.insert((table.to_string(), column.to_string()));
                }
                other => problems.push(format!(
                    "{PRIVACY_INVENTORY}: element `{name}` has an unsupported copy kind `{other}`"
                )),
            }
        }
        for (field, value) in [
            ("subject", el.subject.as_str()),
            ("purpose", el.purpose.as_str()),
            ("tenant_boundary", el.tenant_boundary.as_str()),
            ("retention", el.retention.as_str()),
            ("owner", el.owner.as_str()),
            ("control", el.control.as_str()),
        ] {
            if value.is_empty() {
                problems.push(format!(
                    "{PRIVACY_INVENTORY}: element `{name}` has an empty `{field}`"
                ));
            }
        }
        if !PRIVACY_CONTROL_VOCAB.contains(&el.control.as_str()) {
            problems.push(format!(
                "{PRIVACY_INVENTORY}: element `{name}` has `control: {}`, which is not one of \
                 {{redact, none, forbid}} — a misspelling here would silently misclassify a \
                 column's protection",
                el.control
            ));
        }
        if !PRIVACY_SUBJECT_VOCAB.contains(&el.subject.as_str()) {
            problems.push(format!(
                "{PRIVACY_INVENTORY}: element `{name}` has `subject: {}`, which is not one of \
                 {{payer, staff, merchant, none, system}}",
                el.subject
            ));
        }
    }

    // The authoritative database surface, derived from the migrations.
    let db_columns = migrations_db_columns(root)?;

    // Direction A: a migrated column with no element in the inventory.
    let unclassified: Vec<String> = db_columns
        .iter()
        .filter(|(t, c)| !classified.contains(&(t.clone(), c.clone())))
        .map(|(t, c)| format!("{t}.{c}"))
        .collect();
    if !unclassified.is_empty() {
        problems.push(format!(
            "these migrated columns have no element in {PRIVACY_INVENTORY}:\n  - {}",
            unclassified.join("\n  - ")
        ));
    }

    // Direction B: an inventory column copy naming no live column.
    let stale: Vec<String> = classified
        .iter()
        .filter(|(t, c)| !db_columns.contains(&(t.clone(), c.clone())))
        .map(|(t, c)| format!("{t}.{c}"))
        .collect();
    if !stale.is_empty() {
        problems.push(format!(
            "{PRIVACY_INVENTORY} names these columns that no migration creates (stale or \
             misspelled):\n  - {}",
            stale.join("\n  - ")
        ));
    }

    // Non-database surfaces: unique ids, distinct from element names, present.
    let mut surface_ids = BTreeSet::new();
    for s in &inventory.non_db_surfaces {
        if !surface_ids.insert(s.id.clone()) {
            problems.push(format!(
                "{PRIVACY_INVENTORY}: duplicate non-database surface id `{}`",
                s.id
            ));
        }
        if element_names.contains(&s.id) {
            problems.push(format!(
                "{PRIVACY_INVENTORY}: non-database surface id `{}` collides with an element name",
                s.id
            ));
        }
        if s.surface.is_empty() || s.description.is_empty() {
            problems.push(format!(
                "{PRIVACY_INVENTORY}: non-database surface `{}` is missing `surface` or \
                 `description`",
                s.id
            ));
        }
    }

    // `debug_protections` — every registered type must exist in its file and
    // must NOT derive `Debug` (a hand-written impl is what redacts). Both
    // directions fail: a registered type that derives is an undone
    // protection, and a registered type that no longer exists is a stale
    // registration. `elements` must name live inventory elements, so a
    // misspelled element cannot silently register the wrong protection.
    for protection in &inventory.debug_protections {
        if protection.type_name.is_empty() || protection.file.is_empty() {
            problems.push(format!(
                "{PRIVACY_INVENTORY}: a debug_protections entry is missing `type` or `file`"
            ));
            continue;
        }
        if protection.elements.is_empty() {
            problems.push(format!(
                "{PRIVACY_INVENTORY}: debug_protection `{}` lists no elements — every row must \
                 name the elements its Debug redacts",
                protection.type_name
            ));
        }
        for element in &protection.elements {
            if !element_names.contains(element) {
                problems.push(format!(
                    "{PRIVACY_INVENTORY}: debug_protection `{}` names element `{element}`, which \
                     is not in the inventory",
                    protection.type_name
                ));
            }
        }
        let file = root.join(&protection.file);
        let text = fs::read_to_string(&file).unwrap_or_default();
        if text.is_empty() {
            problems.push(format!(
                "{PRIVACY_INVENTORY}: debug_protection `{}` names `{}`, which does not exist",
                protection.type_name, protection.file
            ));
            continue;
        }
        let scanned = blank_cfg_test_items(&strip_comments(&text));
        let found = declarations(&scanned)
            .into_iter()
            .find(|declaration| declaration.name == protection.type_name);
        let Some(declaration) = found else {
            // Direction B: a registration for a type that no longer exists.
            problems.push(format!(
                "{PRIVACY_INVENTORY}: debug_protection `{}` names a type no longer declared in `{}` \
                 — delete the stale row",
                protection.type_name, protection.file
            ));
            continue;
        };
        // Direction A: a registered type that derives `Debug` has had its
        // protection undone. `attribute_block_before` walks the attributes
        // above a declaration, and takes the *declaration* start (the `pub`,
        // not the `struct` keyword) — the same shape `verify-serde` reads.
        let decl_start = declaration_start(&scanned, declaration.at);
        let attributes = attribute_block_before(&scanned, decl_start);
        if derives_debug(&attributes) {
            problems.push(format!(
                "{PRIVACY_INVENTORY}: debug_protection `{}` (`{}:{}`) derives `Debug` — it must \
                 carry a hand-written, redacting impl (RFC-0002 PR 3)",
                protection.type_name, protection.file, declaration.line
            ));
        }
    }

    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }

    let unmet = inventory
        .non_db_surfaces
        .iter()
        .filter(|s| !s.enumerable)
        .count();
    let unmet_notes = inventory
        .non_db_surfaces
        .iter()
        .filter(|s| !s.unmet.is_empty())
        .count();
    let personal_elements = inventory
        .elements
        .values()
        .filter(|e| e.subject == "payer" || e.subject == "staff" || e.subject == "merchant")
        .count();
    let elements_with_recipients = inventory
        .elements
        .values()
        .filter(|e| !e.recipients.is_empty())
        .count();
    let necessary_count = inventory.elements.values().filter(|e| e.necessary).count();
    let protected_types = inventory.debug_protections.len();
    println!(
        "verify-privacy-inventory: ok — {classified_count} database column(s) classified in \
         {PRIVACY_INVENTORY} across {element_count} elements ({personal_elements} personal-data, \
         {necessary_count} necessary), checked in both directions against {db_count} column(s) \
         derived from {MIGRATIONS_DIR}; {surface_count} non-database surface(s) registered \
         ({unmet} not yet statically enumerable, {unmet_notes} with an unmet note, \
         {elements_with_recipients} element(s) name a recipient); {protected_types} \
         debug_protection(s) registered and checked in both directions",
        classified_count = classified.len(),
        element_count = inventory.elements.len(),
        db_count = db_columns.len(),
        surface_count = inventory.non_db_surfaces.len(),
    );
    Ok(())
}

/// The parsed shape of `schemas/privacy-inventory.yaml`.
#[derive(serde::Deserialize)]
struct PrivacyInventory {
    version: u32,
    elements: BTreeMap<String, PrivacyElement>,
    non_db_surfaces: Vec<PrivacySurface>,
    /// RFC-0002 PR 3 (issue #147). Defaults to empty so an inventory written
    /// before the section existed still parses; the real file carries it.
    #[serde(default)]
    debug_protections: Vec<PrivacyDebugProtection>,
}

/// One type that must carry a hand-written `Debug` rather than
/// `#[derive(Debug)]` (RFC-0002 PR 3, issue #147): the registered
/// personal-data/secret row, input, wire or port type.
#[derive(serde::Deserialize)]
struct PrivacyDebugProtection {
    #[serde(rename = "type")]
    type_name: String,
    file: String,
    elements: Vec<String>,
}

/// One stable data element: the ADR-0020 §1 classification — eight fields, of
/// which the gate checks the six string ones are non-empty — plus the
/// copies (DB columns, and non-DB surfaces once registered) that hold it.
#[derive(serde::Deserialize)]
struct PrivacyElement {
    subject: String,
    purpose: String,
    necessary: bool,
    tenant_boundary: String,
    recipients: Vec<String>,
    retention: String,
    owner: String,
    control: String,
    copies: Vec<PrivacyCopy>,
}

/// One copy of a data element.
#[derive(serde::Deserialize)]
struct PrivacyCopy {
    kind: String,
    table: Option<String>,
    column: Option<String>,
}

/// A registered non-database disclosure surface (ADR-0020 §1).
#[derive(serde::Deserialize)]
struct PrivacySurface {
    id: String,
    surface: String,
    description: String,
    enumerable: bool,
    unmet: String,
}

/// Every `(table, column)` the migrations create — the **final** schema, so a
/// column that a later migration `DROP`s or `RENAME`s is reflected rather than
/// accumulated.
///
/// The migrations are the authoritative schema — `schemas/vpay.cstack` models
/// less than the whole database (ADR-0020, RFC-0002 PR 2) — so the inventory is
/// checked against a parse of the SQL, not against that projection. Handles
/// `CREATE TABLE`, `ALTER TABLE ... ADD/DROP/RENAME COLUMN`, `DROP TABLE`, and
/// strips `--`/`/* */` comments string-aware (0007's `'-----BEGIN%KEY-----%'`).
///
/// # Why `DROP TABLE` is here
///
/// It was not, until this gate's own review. Migration `0009` drops
/// `merchant_api_keys` outright (0008 created it; the merchant-auth model moved
/// to `private_key_jwt` before either shipped), and a parser that models
/// `DROP COLUMN` but not `DROP TABLE` leaves all eight of that table's columns
/// in the derived set. Both directions then agree on a table that does not
/// exist: the gate cannot report them unclassified, and it cannot report the
/// inventory rows naming them as stale. The first inventory written against
/// this parser classified all eight, and
/// `docs/reference/personal-data-inventory.md` published two of them as stored
/// merchant credentials. A privacy inventory that names a table no database
/// has is the "looks more finished than it is" failure with a GDPR artifact
/// attached.
fn migrations_db_columns(root: &Path) -> Result<BTreeSet<(String, String)>, String> {
    let dir = root.join(MIGRATIONS_DIR);
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|e| format!("{MIGRATIONS_DIR}: {e}"))? {
        let entry = entry.map_err(|e| format!("{MIGRATIONS_DIR}: {e}"))?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("sql") {
            files.push(path);
        }
    }
    files.sort();

    // Per-table live column sets, built by replaying the DDL in order.
    let mut tables: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for path in files {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        let text =
            fs::read_to_string(&path).map_err(|e| format!("{MIGRATIONS_DIR}/{name}: {e}"))?;
        let clean = strip_sql_comments(&text);
        for stmt in split_sql_statements(&clean) {
            let stmt = stmt.trim();
            if stmt.is_empty() {
                continue;
            }
            match create_table_parts(stmt) {
                CreateTable::Columns(table, body) => {
                    let columns = create_table_columns(body);
                    if columns.is_empty() {
                        return Err(format!(
                            "{MIGRATIONS_DIR}/{name}: `CREATE TABLE {table}` yields no columns. \
                             A `(LIKE other)` body — or any shape this parser cannot split into \
                             column definitions — derives an empty table, and a table with no \
                             columns is one the inventory can never be asked about. Model the \
                             form in `create_table_columns` rather than letting it through."
                        ));
                    }
                    let cols = tables.entry(table).or_default();
                    for column in columns {
                        cols.insert(column);
                    }
                }
                CreateTable::Unmodelled(table) => {
                    return Err(format!(
                        "{MIGRATIONS_DIR}/{name}: `CREATE TABLE {table}` is a form this parser \
                         does not model — `AS SELECT`, `PARTITION OF`, `INHERITS`, or no column \
                         list where one belongs. Its columns would be derived as none at all, so \
                         BOTH directions of this gate would agree about a table neither can see. \
                         Model it before landing the migration."
                    ));
                }
                CreateTable::No => {
                    if let Some(dropped) = drop_table_targets(stmt) {
                        for table in dropped {
                            tables.remove(&table);
                        }
                    } else if let Some(table) = alter_table_target(stmt) {
                        if kw_end(stmt, &["RENAME", "TO"]).is_some() {
                            return Err(format!(
                                "{MIGRATIONS_DIR}/{name}: `ALTER TABLE {table} RENAME TO ...` is \
                                 not modelled. Every column would stay filed under `{table}`, so \
                                 the inventory would have to keep naming a table that no longer \
                                 exists in order to pass. Model the rename before landing the \
                                 migration."
                            ));
                        }
                        let cols = tables.entry(table).or_default();
                        if let Some((from, to)) = alter_rename_column(stmt)
                            && cols.remove(&from)
                        {
                            cols.insert(to);
                        }
                        for column in alter_add_columns(stmt) {
                            cols.insert(column);
                        }
                        for column in alter_drop_columns(stmt) {
                            cols.remove(&column);
                        }
                    }
                }
            }
        }
    }

    let mut out = BTreeSet::new();
    for (table, cols) in tables {
        for column in cols {
            out.insert((table.clone(), column));
        }
    }
    Ok(out)
}

/// Remove `--` to end-of-line and `/* ... */` comments, replacing every removed
/// byte with a space so the result lines up with `src` byte for byte.
///
/// String-aware: a `--` or `/*` inside a single-quoted SQL string literal is
/// data, not a comment. This matters for real migrations — 0007's
/// `CHECK (private_key_pem LIKE '-----BEGIN%KEY-----%')` begins with `--`, and
/// a naive stripper turns that whole expression into a comment and leaves the
/// `CHECK (` unclosed.
///
/// Bytes throughout, which is the correction rather than a style preference.
/// This pushed `byte as char`, and that maps each byte of a multi-byte
/// character to its own Latin-1 code point and re-encodes it as two: these
/// migrations' comments and `COMMENT ON` bodies are full of `§`, `—` and `±`,
/// so the output was mojibake *and longer than the input* while the doc comment
/// above it claimed length was preserved. Nothing downstream indexed back into
/// `src`, so nothing misparsed — the false claim was the whole of the defect,
/// and in this repository that is the part that matters. The output is valid
/// UTF-8 by construction (a multi-byte character is either copied whole or
/// blanked whole), so the lossy decode never has anything to replace.
fn strip_sql_comments(src: &str) -> String {
    let b = src.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(src.len());
    let mut i = 0;
    let mut in_str = false;
    while let Some(&c) = b.get(i) {
        if c == b'\'' {
            in_str = !in_str;
            out.push(c);
            i += 1;
            continue;
        }
        if !in_str {
            if c == b'-' && b.get(i + 1) == Some(&b'-') {
                while b.get(i).is_some_and(|&x| x != b'\n') {
                    out.push(b' ');
                    i += 1;
                }
                continue;
            }
            if c == b'/' && b.get(i + 1) == Some(&b'*') {
                out.push(b' ');
                out.push(b' ');
                i += 2;
                while b.get(i).is_some()
                    && !(b.get(i) == Some(&b'*') && b.get(i + 1) == Some(&b'/'))
                {
                    out.push(b' ');
                    i += 1;
                }
                if b.get(i).is_some() {
                    out.push(b' ');
                    out.push(b' ');
                    i += 2;
                }
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The byte offset just past `words` — matched in order, ASCII-case-
/// insensitively, separated by one or more whitespace characters, at a word
/// boundary on both ends, and outside any single-quoted string literal.
///
/// This replaces `stmt.to_uppercase().find("CREATE TABLE")`, which was wrong in
/// three ways that all fail the same direction — **open**, with the gate still
/// green. Measured, each one, against this parser before the change:
///
/// * **One literal space.** `CREATE  TABLE t (...)`, `CREATE\tTABLE`, or a
///   `CREATE` left at the end of a wrapped line matched nothing at all, so the
///   whole table — every column of it — was invisible to both directions.
///   `ALTER  TABLE t ADD COLUMN email` silently lost `email`; `DROP  TABLE t`
///   silently left `t` standing, which is the exact defect
///   [`drop_table_targets`] was added to close, reachable again through a
///   second space. Nothing in this repository reformats SQL, so the only thing
///   keeping the old spelling correct was that all 48 migrations happen to be
///   typed with exactly one space.
/// * **No word boundary.** `RECREATE TABLE` contains `CREATE TABLE`.
/// * **String literals.** These migrations' `COMMENT ON` bodies are essays that
///   discuss migrations; one containing the words `DROP TABLE customers` would
///   have removed the real `customers` table from the derived set, silently.
///
/// Matching the bytes of `stmt` itself rather than an uppercased copy also
/// closes a latent offset bug: `str::to_uppercase` is not length-preserving for
/// every input (`'ﬁ'` is three bytes, `"FI"` is two), and offsets found in the
/// copy were being used to index the original.
fn kw_end(stmt: &str, words: &[&str]) -> Option<usize> {
    let b = stmt.as_bytes();
    let mut in_str = false;
    for i in 0..b.len() {
        if b.get(i) == Some(&b'\'') {
            in_str = !in_str;
            continue;
        }
        if in_str {
            continue;
        }
        if i > 0 && b.get(i - 1).is_some_and(|c| is_sql_ident_byte(*c)) {
            continue;
        }
        if let Some(end) = words_at(b, i, words) {
            return Some(end);
        }
    }
    None
}

/// `words` in order starting exactly at `at`, whitespace-separated, ending on a
/// word boundary — the offset just past the last one.
///
/// Unlike [`kw_end`] this does not search: it answers "is this the keyword
/// sequence, right here", which is what an optional clause such as
/// `IF NOT EXISTS` needs after the caller has skipped to its position.
fn words_at(b: &[u8], at: usize, words: &[&str]) -> Option<usize> {
    let mut i = at;
    for (n, word) in words.iter().enumerate() {
        if n > 0 {
            let before = i;
            i = skip_space(b, i);
            if i == before {
                return None;
            }
        }
        let end = i.checked_add(word.len())?;
        if !b
            .get(i..end)
            .is_some_and(|s| s.eq_ignore_ascii_case(word.as_bytes()))
        {
            return None;
        }
        i = end;
    }
    if b.get(i).is_some_and(|c| is_sql_ident_byte(*c)) {
        return None;
    }
    Some(i)
}

/// The first offset at or after `from` that is not ASCII whitespace.
fn skip_space(b: &[u8], from: usize) -> usize {
    let mut i = from;
    while b.get(i).is_some_and(|c| c.is_ascii_whitespace()) {
        i += 1;
    }
    i
}

/// Whether `c` can appear inside an unquoted SQL identifier, so that a keyword
/// match beginning or ending on it is a match in the middle of a name.
fn is_sql_ident_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}

/// A table or column name as the derived set spells it: last dot-segment,
/// unquoted, no trailing semicolon, lowercased.
///
/// **Schema qualification is dropped, not kept.** The five
/// `CREATE TABLE authkestra.oauth_*` tables in `0006`/`0013` are filed under
/// their bare names, which is the spelling `schemas/privacy-inventory.yaml`
/// uses and the one `docs/reference/personal-data-inventory.md` publishes. Two
/// tables of the same bare name in different schemas would merge into one entry
/// here, and a column of either would then satisfy a classification written for
/// the other. No such pair exists today — 31 created tables, 31 distinct bare
/// names — and the reference page says so in its own words rather than leaving
/// the reader to rediscover it.
fn normalise_sql_name(raw: &str) -> String {
    raw.rsplit('.')
        .next()
        .unwrap_or(raw)
        .trim_matches('"')
        .trim_end_matches(';')
        .to_lowercase()
}

/// What a statement is, as far as deriving a column set goes.
///
/// # Why an `Unmodelled` arm exists
///
/// The alternative is silence, and silence here is the one failure this
/// repository will not accept from a check. A `CREATE TABLE` this parser could
/// not decompose used to return `None`, fall through to the `DROP`/`ALTER`
/// branches, match neither, and be skipped — so the table entered the derived
/// set as *nothing*. Both directions of the gate then agree, for the same
/// reason: direction A cannot report columns it never derived, and direction B
/// has no stale row to find because an honest author classified none. A green
/// gate over an unclassified table is precisely what
/// `verify-privacy-inventory` exists to make impossible.
///
/// Measured against this parser before the change, each deriving an empty set
/// and passing: `CREATE TABLE t AS SELECT ...`,
/// `CREATE TABLE t (LIKE u INCLUDING ALL)`, and
/// `CREATE TABLE t PARTITION OF u FOR VALUES ...`. None of the three appears in
/// `backends/migrations` today. The refusal is what keeps that a fact the gate
/// holds rather than one a reviewer has to re-establish.
#[derive(Debug, PartialEq, Eq)]
enum CreateTable<'a> {
    /// Not a `CREATE TABLE` statement.
    No,
    /// `CREATE TABLE <name> (<body>)`: the normalised name, and the body
    /// between the outer parentheses.
    Columns(String, &'a str),
    /// A `CREATE TABLE` whose column list this parser cannot read. Carries the
    /// table name, for the refusal message.
    Unmodelled(String),
}

/// Classify `stmt`, and if it is a `CREATE TABLE` read its name and body.
fn create_table_parts(stmt: &str) -> CreateTable<'_> {
    let Some(after_kw) = kw_end(stmt, &["CREATE", "TABLE"]) else {
        return CreateTable::No;
    };
    let b = stmt.as_bytes();
    let mut i = skip_space(b, after_kw);
    if let Some(end) = words_at(b, i, &["IF", "NOT", "EXISTS"]) {
        i = skip_space(b, end);
    }
    let name_start = i;
    while b
        .get(i)
        .is_some_and(|&c| !(c.is_ascii_whitespace() || c == b'('))
    {
        i += 1;
    }
    let Some(raw) = stmt.get(name_start..i) else {
        return CreateTable::No;
    };
    let table = normalise_sql_name(raw);
    if table.is_empty() {
        return CreateTable::Unmodelled(raw.to_string());
    }
    i = skip_space(b, i);
    if b.get(i) != Some(&b'(') {
        // `AS SELECT`, `PARTITION OF`, or anything else where a column list
        // should be.
        return CreateTable::Unmodelled(table);
    }
    let body_start = i + 1;
    let mut depth = 1i32;
    let mut in_str = false;
    let mut j = body_start;
    while j < b.len() {
        match b.get(j) {
            Some(&b'\'') => in_str = !in_str,
            Some(&b'(') if !in_str => depth += 1,
            Some(&b')') if !in_str => {
                depth -= 1;
                if depth == 0 {
                    let (Some(body), Some(tail)) = (stmt.get(body_start..j), stmt.get(j..)) else {
                        return CreateTable::Unmodelled(table);
                    };
                    // `INHERITS (parent)` adds every column of the parent, and
                    // this parse sees none of them.
                    if kw_end(tail, &["INHERITS"]).is_some() {
                        return CreateTable::Unmodelled(table);
                    }
                    return CreateTable::Columns(table, body);
                }
            }
            _ => {}
        }
        j += 1;
    }
    CreateTable::Unmodelled(table)
}

/// The column names defined in a `CREATE TABLE` body (skips constraint lines).
fn create_table_columns(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in split_top_level(body, ',') {
        let part = part.trim();
        if part.is_empty() || is_constraint_line(part) {
            continue;
        }
        if let Some((name, _)) = part.split_once(char::is_whitespace) {
            let name = name.trim_matches('"').to_lowercase();
            if name != "constraint" {
                out.push(name);
            }
        }
    }
    out
}

/// Split `s` on `;` at statement boundaries, outside single-quoted string
/// literals. A `;` inside a string is data, not a statement terminator — a
/// `CHECK (a = 'x; y')` or `DEFAULT 'a;b'` must not truncate the statement and
/// silently drop the columns after it.
fn split_sql_statements(s: &str) -> Vec<&str> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    let mut in_str = false;
    let mut i = 0;
    while let Some(&c) = b.get(i) {
        if c == b'\'' {
            in_str = !in_str;
        } else if c == b';' && !in_str {
            out.push(s.get(start..i).unwrap_or(""));
            start = i + 1;
        }
        i += 1;
    }
    out.push(s.get(start..).unwrap_or(""));
    out
}

/// Split `s` on `sep` at parenthesis depth zero, outside single-quoted string
/// literals.
fn split_top_level(s: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut cur = String::new();
    for ch in s.chars() {
        if ch == '\'' {
            in_str = !in_str;
        }
        match ch {
            '(' if !in_str => depth += 1,
            ')' if !in_str => depth -= 1,
            _ => {}
        }
        if ch == sep && depth == 0 && !in_str {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
    }
    out.push(cur);
    out
}

/// Whether a `CREATE TABLE` body part opens a constraint rather than a column.
///
/// The keyword must be a whole word. `up.starts_with(k)` alone would read a
/// column named `unique_reference`, `check_digit` or `like_count` as a table
/// constraint and drop it from the derived set — and a column the parser never
/// derives is a column the gate cannot report as unclassified, which is the one
/// way this check can be wrong without saying so. No such column exists today;
/// the boundary is here so that adding one is an ordinary gate failure rather
/// than a silent hole (`a_column_named_after_a_constraint_keyword_is_a_column`).
fn is_constraint_line(part: &str) -> bool {
    const KW: [&str; 8] = [
        "CONSTRAINT",
        "PRIMARY KEY",
        "UNIQUE",
        "FOREIGN KEY",
        "CHECK",
        "EXCLUDE",
        "REFERENCES",
        "LIKE",
    ];
    let up = part.to_uppercase();
    KW.iter().any(|k| {
        up.starts_with(k)
            && up
                .get(k.len()..)
                .and_then(|rest| rest.chars().next())
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
    })
}

/// The tables a `DROP TABLE [IF EXISTS] a, b [CASCADE|RESTRICT]` removes.
///
/// `None` when `stmt` is not a `DROP TABLE` at all, so the caller can tell
/// "not this statement" from "this statement drops nothing". Schema
/// qualification and quoting are normalised exactly as
/// [`create_table_parts`] and [`alter_table_target`] normalise them, or the
/// name removed would not be the name inserted.
fn drop_table_targets(stmt: &str) -> Option<Vec<String>> {
    let after_kw = kw_end(stmt, &["DROP", "TABLE"])?;
    let b = stmt.as_bytes();
    let mut start = skip_space(b, after_kw);
    if let Some(end) = words_at(b, start, &["IF", "EXISTS"]) {
        start = skip_space(b, end);
    }
    let mut out = Vec::new();
    for raw in stmt.get(start..)?.split(',') {
        let name = normalise_sql_name(raw.split_whitespace().next().unwrap_or_default());
        if name.is_empty() || name == "cascade" || name == "restrict" {
            continue;
        }
        out.push(name);
    }
    Some(out)
}

/// If `stmt` is an `ALTER TABLE`, the normalised target table name.
///
/// `ALTER TABLE ONLY t ...` would read `only` as the table — a form no
/// migration uses, and one that fails *closed*: the columns land under a table
/// nothing classifies, so direction A reports them. Named here rather than
/// handled, because a fail-closed gap costs a reviewer one run and a
/// fail-open one costs nothing until it matters.
fn alter_table_target(stmt: &str) -> Option<String> {
    let after_kw = kw_end(stmt, &["ALTER", "TABLE"])?;
    let b = stmt.as_bytes();
    let mut i = skip_space(b, after_kw);
    if let Some(end) = words_at(b, i, &["IF", "EXISTS"]) {
        i = skip_space(b, end);
    }
    let start = i;
    while b.get(i).is_some_and(|&c| !c.is_ascii_whitespace()) {
        i += 1;
    }
    let name = normalise_sql_name(stmt.get(start..i)?);
    if name.is_empty() { None } else { Some(name) }
}

/// Whether the character before `at` would put a keyword match in the middle of
/// an identifier.
///
/// [`is_constraint_line`] grew a word boundary on the *trailing* side for the
/// same reason; this is the leading one, and it was missing from both
/// [`alter_add_columns`] and [`alter_drop_columns`]. Measured:
/// `ALTER TABLE t ADD COLUMN c my_add TEXT` derived a phantom column `text`,
/// because the `add` ending `my_add` matched. That direction fails *closed* —
/// a column nothing classifies is reported — so it cost a confusing gate
/// failure rather than a silent pass, but a parser that invents columns is one
/// nobody can read the output of.
fn preceded_by_ident_char(chars: &[char], at: usize) -> bool {
    at.checked_sub(1)
        .and_then(|p| chars.get(p))
        .is_some_and(|c| is_ident_char(*c))
}

/// Whether `chars[j..]` begins with `kw` (case-insensitive), when that many
/// characters are in bounds.
fn is_kw_at(chars: &[char], j: usize, kw: &str) -> bool {
    chars.get(j..j + kw.len()).is_some_and(|s| {
        kw.chars()
            .zip(s.iter())
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
    })
}

/// Every column an `ALTER TABLE ... ADD [COLUMN]` adds, skipping `ADD
/// CONSTRAINT`, anything inside a constraint's parentheses, and anything inside
/// a single-quoted string literal.
fn alter_add_columns(stmt: &str) -> Vec<String> {
    let chars: Vec<char> = stmt.chars().collect();
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars.get(i).copied().unwrap_or_default();
        if ch == '\'' {
            in_str = !in_str;
        }
        match ch {
            '(' if !in_str => depth += 1,
            ')' if !in_str => depth -= 1,
            _ => {}
        }
        let is_add = !in_str
            && depth == 0
            && !preceded_by_ident_char(&chars, i)
            && is_kw_at(&chars, i, "ADD")
            && chars
                .get(i + 3)
                .is_none_or(|c| c.is_whitespace() || *c == '(');
        if !is_add {
            i += 1;
            continue;
        }
        let mut j = i + 3;
        while chars.get(j).is_some_and(|c| c.is_whitespace()) {
            j += 1;
        }
        // Skip `ADD CONSTRAINT ...` wholesale; its body is at depth > 0 so its
        // own `ADD`s are ignored anyway, but skipping the keyword keeps the
        // parse honest about the shape.
        if is_kw_at(&chars, j, "CONSTRAINT") {
            i = j + "CONSTRAINT".len();
            continue;
        }
        if is_kw_at(&chars, j, "COLUMN") {
            j += "COLUMN".len();
            while chars.get(j).is_some_and(|c| c.is_whitespace()) {
                j += 1;
            }
        }
        if is_kw_at(&chars, j, "IF NOT EXISTS") {
            j += "IF NOT EXISTS".len();
            while chars.get(j).is_some_and(|c| c.is_whitespace()) {
                j += 1;
            }
        }
        let mut k = j;
        while chars
            .get(k)
            .is_some_and(|c| c.is_alphanumeric() || *c == '_' || *c == '"')
        {
            k += 1;
        }
        let name: String = chars
            .get(j..k)
            .map(|s| s.iter().collect::<String>())
            .unwrap_or_default()
            .trim_matches('"')
            .to_lowercase();
        if !name.is_empty() && name != "constraint" {
            out.push(name);
        }
        i = k;
    }
    out
}

/// The columns an `ALTER TABLE ... DROP COLUMN` (or `DROP col`) removes,
/// skipping `DROP CONSTRAINT` and anything inside a single-quoted string.
fn alter_drop_columns(stmt: &str) -> Vec<String> {
    let chars: Vec<char> = stmt.chars().collect();
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars.get(i).copied().unwrap_or_default();
        if ch == '\'' {
            in_str = !in_str;
        }
        match ch {
            '(' if !in_str => depth += 1,
            ')' if !in_str => depth -= 1,
            _ => {}
        }
        let is_drop = !in_str
            && depth == 0
            && !preceded_by_ident_char(&chars, i)
            && is_kw_at(&chars, i, "DROP")
            && chars
                .get(i + 4)
                .is_none_or(|c| c.is_whitespace() || *c == '(');
        if !is_drop {
            i += 1;
            continue;
        }
        let mut j = i + 4;
        while chars.get(j).is_some_and(|c| c.is_whitespace()) {
            j += 1;
        }
        // Skip `DROP CONSTRAINT` (a constraint, not a column).
        if is_kw_at(&chars, j, "CONSTRAINT") {
            i = j + "CONSTRAINT".len();
            continue;
        }
        if is_kw_at(&chars, j, "COLUMN") {
            j += "COLUMN".len();
            while chars.get(j).is_some_and(|c| c.is_whitespace()) {
                j += 1;
            }
        }
        if is_kw_at(&chars, j, "IF EXISTS") {
            j += "IF EXISTS".len();
            while chars.get(j).is_some_and(|c| c.is_whitespace()) {
                j += 1;
            }
        }
        let mut k = j;
        while chars
            .get(k)
            .is_some_and(|c| c.is_alphanumeric() || *c == '_' || *c == '"')
        {
            k += 1;
        }
        let name: String = chars
            .get(j..k)
            .map(|s| s.iter().collect::<String>())
            .unwrap_or_default()
            .trim_matches('"')
            .to_lowercase();
        if !name.is_empty() && name != "constraint" {
            out.push(name);
        }
        i = k;
    }
    out
}

/// The `(from, to)` of an `ALTER TABLE ... RENAME COLUMN a TO b`, if any.
///
/// `RENAME CONSTRAINT a TO b` (migration `0010`) and `RENAME TO b` are *not*
/// this: [`kw_end`] requires `RENAME` and `COLUMN` to be adjacent words, so
/// neither matches. The table rename is refused outright in
/// [`migrations_db_columns`] rather than silently treated as no-op.
fn alter_rename_column(stmt: &str) -> Option<(String, String)> {
    let after_kw = kw_end(stmt, &["RENAME", "COLUMN"])?;
    let b = stmt.as_bytes();
    let mut i = skip_space(b, after_kw);
    let from_start = i;
    while b.get(i).is_some_and(|&c| !c.is_ascii_whitespace()) {
        i += 1;
    }
    let from = normalise_sql_name(stmt.get(from_start..i)?);
    i = skip_space(b, i);
    if let Some(end) = words_at(b, i, &["TO"]) {
        i = skip_space(b, end);
    }
    let to_start = i;
    while b.get(i).is_some_and(|&c| !c.is_ascii_whitespace()) {
        i += 1;
    }
    let to = normalise_sql_name(stmt.get(to_start..i)?);
    if from.is_empty() || to.is_empty() {
        None
    } else {
        Some((from, to))
    }
}

#[cfg(test)]
mod privacy_inventory_tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn tmp_root() -> PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let d = std::env::temp_dir().join(format!("vpay-priv-inv-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let _ = fs::create_dir_all(d.join("backends/migrations"));
        let _ = fs::create_dir_all(d.join("schemas"));
        d
    }

    fn write(root: &Path, migration: &str, inventory: &str) {
        fs::write(root.join("backends/migrations/0001_test.sql"), migration).unwrap();
        fs::write(root.join("schemas/privacy-inventory.yaml"), inventory).unwrap();
    }

    const OK_INV: &str = r#"
version: 1
elements:
  customer_email:
    subject: payer
    purpose: merchant-identity
    necessary: false
    tenant_boundary: merchant
    recipients: []
    retention: customer
    owner: maintainer
    control: redact
    copies:
    - kind: column
      table: customers
      column: email
  sys_status:
    subject: none
    purpose: system
    necessary: true
    tenant_boundary: merchant
    recipients: []
    retention: operational
    owner: maintainer
    control: none
    copies:
    - kind: column
      table: customers
      column: status
non_db_surfaces:
- id: logs
  surface: telemetry
  description: x
  enumerable: false
  unmet: n
"#;

    const OK_MIG: &str = "CREATE TABLE customers ( email TEXT, status TEXT );";

    #[test]
    fn a_classified_tree_passes() {
        let root = tmp_root();
        write(&root, OK_MIG, OK_INV);
        assert!(verify_privacy_inventory(&root).is_ok(), "expected ok");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_migrated_column_without_an_element_fails_direction_a() {
        let root = tmp_root();
        write(
            &root,
            "CREATE TABLE customers ( email TEXT, status TEXT, phone TEXT );",
            OK_INV,
        );
        let err = verify_privacy_inventory(&root).unwrap_err();
        assert!(err.contains("customers.phone"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_stale_inventory_column_fails_direction_b() {
        let root = tmp_root();
        let inv = OK_INV.replace(
            "column: email",
            "column: email\n    - kind: column\n      table: customers\n      column: ghost",
        );
        write(&root, OK_MIG, &inv);
        let err = verify_privacy_inventory(&root).unwrap_err();
        assert!(err.contains("customers.ghost"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_duplicate_surface_id_fails() {
        let root = tmp_root();
        let dup =
            "- id: logs\n  surface: telemetry\n  description: x\n  enumerable: false\n  unmet: n";
        let inv = OK_INV.replace(dup, &format!("{dup}\n{dup}"));
        write(&root, OK_MIG, &inv);
        let err = verify_privacy_inventory(&root).unwrap_err();
        assert!(
            err.contains("duplicate non-database surface id `logs`"),
            "err: {err}"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_surface_id_colliding_with_an_element_fails() {
        let root = tmp_root();
        let inv = OK_INV.replace("- id: logs", "- id: customer_email");
        write(&root, OK_MIG, &inv);
        let err = verify_privacy_inventory(&root).unwrap_err();
        assert!(err.contains("collides with an element name"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn strip_comments_is_string_aware() {
        let src = "-- lead\nCHECK (a LIKE '-----BEGIN%KEY-----%'),\n/* block */ b TEXT";
        let out = strip_sql_comments(src);
        assert!(out.contains("'-----BEGIN%KEY-----%'"), "out: {out}");
        assert!(out.contains("b TEXT"), "out: {out}");
        assert!(!out.contains("lead"), "out: {out}");
        assert!(!out.contains("block"), "out: {out}");
    }

    #[test]
    fn rename_and_drop_model_the_final_schema() {
        let root = tmp_root();
        fs::write(
            root.join("backends/migrations/0001_test.sql"),
            "CREATE TABLE t (id TEXT, secret TEXT);\
             \nALTER TABLE t RENAME COLUMN id TO kid;\
             \nALTER TABLE t DROP COLUMN secret;",
        )
        .unwrap();
        let cols = migrations_db_columns(&root).unwrap();
        assert!(cols.contains(&("t".into(), "kid".into())));
        assert!(!cols.contains(&("t".into(), "secret".into())));
        assert!(!cols.contains(&("t".into(), "id".into())));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn alter_drop_columns_skips_constraints() {
        let cols = alter_drop_columns(
            "ALTER TABLE t DROP CONSTRAINT c1; ALTER TABLE t DROP COLUMN secret;",
        );
        assert_eq!(cols, vec!["secret".to_string()]);
    }

    #[test]
    fn create_table_columns_skips_constraints() {
        let cols = create_table_columns(
            "id TEXT, name TEXT NOT NULL, CONSTRAINT c CHECK (length(name) > 0)",
        );
        assert_eq!(cols, vec!["id".to_string(), "name".to_string()]);
    }

    #[test]
    fn a_semicolon_inside_a_string_does_not_split_statements() {
        let stmts = split_sql_statements(
            "CREATE TABLE t (a TEXT);\nCOMMENT ON COLUMN t.a IS 'semi; colon';\nCREATE TABLE u (b TEXT);",
        );
        // A trailing `;` yields a final empty element; the `;` inside the
        // string literal must not add a boundary.
        let non_empty: Vec<&str> = stmts
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        assert_eq!(non_empty.len(), 3, "stmts: {stmts:?}");
        assert!(
            non_empty
                .get(1)
                .is_some_and(|s| s.contains("'semi; colon'")),
            "stmts: {stmts:?}"
        );
    }

    #[test]
    fn a_comma_inside_a_string_does_not_split_create_body() {
        let parts = split_top_level("a TEXT DEFAULT 'x, y', b TEXT", ',');
        assert_eq!(parts.len(), 2, "parts: {parts:?}");
        assert!(parts.first().is_some_and(|p| p.contains("'x, y'")));
    }

    #[test]
    fn an_add_or_drop_inside_a_string_is_not_a_column_operation() {
        // `note` is a real added column; `word` inside the DEFAULT string is
        // not. The ADD inside the string must not be read as a second column.
        assert_eq!(
            alter_add_columns("ALTER TABLE t ADD COLUMN note TEXT DEFAULT 'ADD word';"),
            vec!["note".to_string()]
        );
        // There is no DROP COLUMN here; `DROP` inside the string must not be
        // read as one.
        assert!(
            alter_drop_columns("ALTER TABLE t ADD COLUMN note TEXT DEFAULT 'DROP word';")
                .is_empty()
        );
    }

    #[test]
    fn a_dropped_table_leaves_no_columns_behind() {
        // Migration 0009's shape: 0008 creates `merchant_api_keys`, 0009 drops
        // it. Before `DROP TABLE` was modelled, all eight columns stayed in the
        // derived set, so neither direction of the gate could see that the
        // inventory was classifying a table no database has.
        let root = tmp_root();
        fs::write(
            root.join("backends/migrations/0001_create.sql"),
            "CREATE TABLE merchant_api_keys (id TEXT, key_digest TEXT);",
        )
        .unwrap();
        fs::write(
            root.join("backends/migrations/0002_drop.sql"),
            "DROP TABLE merchant_api_keys;",
        )
        .unwrap();
        let cols = migrations_db_columns(&root).unwrap();
        assert!(
            !cols.iter().any(|(table, _)| table == "merchant_api_keys"),
            "a dropped table must leave nothing behind: {cols:?}"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_stale_row_naming_a_dropped_tables_column_fails_direction_b() {
        // The other half of the same defect, through the real gate: an element
        // copy naming a column of a dropped table must fail, exactly as one
        // naming a column that never existed does.
        let root = tmp_root();
        fs::write(
            root.join("backends/migrations/0001_create.sql"),
            "CREATE TABLE customers ( email TEXT, status TEXT );\
             \nCREATE TABLE merchant_api_keys ( key_digest TEXT );",
        )
        .unwrap();
        fs::write(
            root.join("backends/migrations/0002_drop.sql"),
            "DROP TABLE merchant_api_keys;",
        )
        .unwrap();
        let inv = OK_INV.replace(
            "column: email",
            "column: email\n    - kind: column\n      table: merchant_api_keys\n      column: key_digest",
        );
        fs::write(root.join("schemas/privacy-inventory.yaml"), inv).unwrap();
        let err = verify_privacy_inventory(&root).unwrap_err();
        assert!(err.contains("merchant_api_keys.key_digest"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_column_named_after_a_constraint_keyword_is_a_column() {
        // `up.starts_with("UNIQUE")` alone swallows `unique_reference`, and a
        // column the parser never derives is one the gate cannot report as
        // unclassified — the only way this check fails silently.
        let cols = create_table_columns(
            "unique_reference TEXT, check_digit INT, like_count INT, \
             UNIQUE (unique_reference), CHECK (check_digit > 0)",
        );
        assert_eq!(
            cols,
            vec![
                "unique_reference".to_string(),
                "check_digit".to_string(),
                "like_count".to_string()
            ]
        );
    }

    #[test]
    fn an_out_of_vocabulary_control_fails() {
        let root = tmp_root();
        let inv = OK_INV.replace("control: redact", "control: redcat");
        write(&root, OK_MIG, &inv);
        let err = verify_privacy_inventory(&root).unwrap_err();
        assert!(
            err.contains("not one of {redact, none, forbid}"),
            "err: {err}"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_out_of_vocabulary_subject_fails() {
        let root = tmp_root();
        let inv = OK_INV.replace("subject: payer", "subject: payor");
        write(&root, OK_MIG, &inv);
        let err = verify_privacy_inventory(&root).unwrap_err();
        assert!(
            err.contains("not one of {payer, staff, merchant, none, system}"),
            "err: {err}"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_unsupported_copy_kind_fails() {
        let root = tmp_root();
        let inv = OK_INV.replace(
            "- kind: column\n      table: customers",
            "- kind: logline\n      table: customers",
        );
        write(&root, OK_MIG, &inv);
        let err = verify_privacy_inventory(&root).unwrap_err();
        assert!(
            err.contains("unsupported copy kind `logline`"),
            "err: {err}"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_inventory_of_another_version_is_refused_rather_than_read() {
        let root = tmp_root();
        write(&root, OK_MIG, &OK_INV.replace("version: 1", "version: 2"));
        let err = verify_privacy_inventory(&root).unwrap_err();
        assert!(err.contains("unsupported version 2"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    /// The derived column set for one migration file, or the gate's refusal.
    fn derive(sql: &str) -> Result<BTreeSet<(String, String)>, String> {
        let root = tmp_root();
        fs::write(root.join("backends/migrations/0001_test.sql"), sql).unwrap();
        let out = migrations_db_columns(&root);
        let _ = fs::remove_dir_all(&root);
        out
    }

    fn has(cols: &BTreeSet<(String, String)>, table: &str, column: &str) -> bool {
        cols.contains(&(table.to_string(), column.to_string()))
    }

    #[test]
    fn a_keyword_pair_survives_any_whitespace_between_its_words() {
        // THE defect this parser could have shipped with. `up.find("CREATE
        // TABLE")` matched one literal space, so a second space, a tab, or a
        // line break after `CREATE` made the whole table — every column of it —
        // invisible to BOTH directions of the gate, silently. Nothing in this
        // repository reformats SQL; the only thing keeping it correct was that
        // all 48 migrations happen to be typed with one space.
        for sql in [
            "CREATE  TABLE t (id TEXT, email TEXT);",
            "CREATE\tTABLE t (id TEXT, email TEXT);",
            "CREATE\n  TABLE t (id TEXT, email TEXT);",
        ] {
            let cols = derive(sql).unwrap();
            assert!(has(&cols, "t", "email"), "sql: {sql:?} -> {cols:?}");
        }

        // The same for the other two statement kinds: an added column must not
        // go missing, and a dropped table must not survive.
        let cols =
            derive("CREATE TABLE t (id TEXT);\nALTER  TABLE t ADD COLUMN email TEXT;").unwrap();
        assert!(has(&cols, "t", "email"), "{cols:?}");
        let cols = derive("CREATE TABLE t (id TEXT);\nDROP\nTABLE t;").unwrap();
        assert!(
            cols.is_empty(),
            "a dropped table must not survive: {cols:?}"
        );
        let cols =
            derive("CREATE TABLE t (id TEXT);\nALTER TABLE t RENAME  COLUMN id TO kid;").unwrap();
        assert!(has(&cols, "t", "kid") && !has(&cols, "t", "id"), "{cols:?}");
    }

    #[test]
    fn a_keyword_inside_an_identifier_is_not_a_keyword() {
        // Leading word boundary. `RECREATE TABLE` is not `CREATE TABLE`, and
        // the `add` that ends `my_add` is not an `ADD` clause — the latter used
        // to invent a column called `text`.
        let cols =
            derive("CREATE TABLE t (id TEXT);\nALTER TABLE t ADD COLUMN c my_add TEXT;").unwrap();
        assert!(has(&cols, "t", "c"), "{cols:?}");
        assert!(!has(&cols, "t", "text"), "no phantom column: {cols:?}");
        assert_eq!(kw_end("RECREATE TABLE t", &["CREATE", "TABLE"]), None);
    }

    #[test]
    fn a_ddl_keyword_inside_a_string_literal_is_data() {
        // These migrations' `COMMENT ON` bodies are essays that discuss
        // migrations. One containing the words `DROP TABLE customers` must not
        // remove the real `customers` table from the derived set — that is a
        // silent, fail-open erasure of every column the gate would have asked
        // about.
        let cols = derive(
            "CREATE TABLE customers (email TEXT);\n             COMMENT ON TABLE customers IS 'migration 0009 ran DROP TABLE customers here';",
        )
        .unwrap();
        assert!(has(&cols, "customers", "email"), "{cols:?}");
    }

    #[test]
    fn a_create_table_the_parser_cannot_read_is_refused_not_skipped() {
        // Each of these derived an EMPTY column set and passed, before the
        // refusal: no columns to report unclassified, and no inventory row to
        // call stale, so both directions agreed about a table neither could
        // see. None appears in backends/migrations today — the refusal is what
        // keeps that true rather than re-checked.
        for sql in [
            "CREATE TABLE t AS SELECT a, b FROM u;",
            "CREATE TABLE t PARTITION OF u FOR VALUES FROM (1) TO (2);",
            "CREATE TABLE t (id TEXT) INHERITS (u);",
        ] {
            let err = derive(sql).unwrap_err();
            assert!(
                err.contains("does not model") && err.contains("`CREATE TABLE t`"),
                "sql: {sql:?} err: {err}"
            );
        }
        // A `(LIKE other)` body parses, but every part of it reads as a
        // constraint, so the table derives no columns at all.
        let err = derive("CREATE TABLE t (LIKE u INCLUDING ALL);").unwrap_err();
        assert!(err.contains("yields no columns"), "err: {err}");
    }

    #[test]
    fn a_table_rename_is_refused_rather_than_silently_ignored() {
        // `ALTER TABLE t RENAME TO u` left every column filed under `t`, so the
        // inventory could only pass by naming a table that no longer exists.
        let err = derive("CREATE TABLE t (id TEXT);\nALTER TABLE t RENAME TO u;").unwrap_err();
        assert!(err.contains("RENAME TO"), "err: {err}");
        // A column rename and a CONSTRAINT rename are not that, and must still
        // work — migration 0010 does both.
        let cols = derive(
            "CREATE TABLE t (id TEXT);\n             ALTER TABLE t RENAME CONSTRAINT c1 TO c2;\n             ALTER TABLE t RENAME COLUMN id TO kid;",
        )
        .unwrap();
        assert!(has(&cols, "t", "kid"), "{cols:?}");
    }

    #[test]
    fn strip_comments_preserves_byte_length_and_multibyte_text() {
        // It pushed `byte as char`, which re-encoded every byte of a multi-byte
        // character as its own Latin-1 code point: the output was mojibake and
        // LONGER than the input, while the doc comment claimed length was
        // preserved. These migrations are full of `§`, `—` and `±`.
        let src = "-- a § comment —
COMMENT ON TABLE t IS 'RFC 7523 §3 — ±1 step';";
        let out = strip_sql_comments(src);
        assert_eq!(out.len(), src.len(), "byte length must be preserved");
        assert!(out.contains("'RFC 7523 §3 — ±1 step'"), "out: {out}");
        assert!(!out.contains("comment"), "out: {out}");
    }

    #[test]
    fn an_alter_clause_inside_parentheses_is_not_a_column_operation() {
        // `alter_add_columns` guarded on depth; `alter_drop_columns` did not, so
        // a `DROP` inside a constraint body was read as a dropped column.
        let cols = derive(
            "CREATE TABLE t (id TEXT, email TEXT);\n             ALTER TABLE t ADD CONSTRAINT c CHECK (id <> 'x' AND (DROP email) IS NULL);",
        )
        .unwrap();
        assert!(has(&cols, "t", "email"), "{cols:?}");
    }

    // -- `debug_protections` (RFC-0002 PR 3) --

    const OK_INV_WITH_PROTECTION: &str = r#"
version: 1
elements:
  customer_email:
    subject: payer
    purpose: merchant-identity
    necessary: false
    tenant_boundary: merchant
    recipients: []
    retention: customer
    owner: maintainer
    control: redact
    copies:
    - kind: column
      table: customers
      column: email
  sys_status:
    subject: none
    purpose: system
    necessary: true
    tenant_boundary: merchant
    recipients: []
    retention: operational
    owner: maintainer
    control: none
    copies:
    - kind: column
      table: customers
      column: status
non_db_surfaces:
- id: logs
  surface: telemetry
  description: x
  enumerable: false
  unmet: n
debug_protections:
- type: CustomerRow
  file: backends/crates/vpay-db/src/customers.rs
  elements: [customer_email]
"#;

    /// The protected type exists and carries a hand-written `Debug`.
    const OK_SRC: &str = r#"
pub struct CustomerRow {
    pub email: Option<String>,
}

impl std::fmt::Debug for CustomerRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CustomerRow")
            .field("email", &"[redacted]")
            .finish()
    }
}
"#;

    fn write_with_src(root: &Path, inventory: &str, src: &str) {
        write(root, OK_MIG, inventory);
        let dir = root.join("backends/crates/vpay-db/src");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("customers.rs"), src).unwrap();
    }

    #[test]
    fn a_registered_type_with_a_hand_written_debug_passes() {
        let root = tmp_root();
        write_with_src(&root, OK_INV_WITH_PROTECTION, OK_SRC);
        assert!(verify_privacy_inventory(&root).is_ok(), "expected ok");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_registered_type_that_derives_debug_fails_direction_a() {
        let root = tmp_root();
        let derived = r#"
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct CustomerRow {
    pub email: Option<String>,
}
"#;
        write_with_src(&root, OK_INV_WITH_PROTECTION, derived);
        let err = verify_privacy_inventory(&root).unwrap_err();
        assert!(err.contains("CustomerRow"), "err: {err}");
        assert!(err.contains("derives `Debug`"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    /// A path-qualified derive is still `Debug`. Review of PR #268 mutated
    /// `ChargeRow` to `#[derive(std::fmt::Debug)]` and the gate passed,
    /// because the comparison was `== "Debug"` on the whole path.
    #[test]
    fn a_registered_type_that_derives_a_path_qualified_debug_fails_direction_a() {
        for spelling in [
            "std::fmt::Debug",
            "core::fmt::Debug",
            "fmt::Debug",
            "::std::fmt::Debug",
        ] {
            let root = tmp_root();
            let derived = format!(
                "#[derive(Clone, {spelling}, PartialEq)]\npub struct CustomerRow {{\n    pub email: Option<String>,\n}}\n"
            );
            write_with_src(&root, OK_INV_WITH_PROTECTION, &derived);
            let err = verify_privacy_inventory(&root)
                .expect_err(&format!("`{spelling}` must be refused"));
            assert!(err.contains("CustomerRow"), "{spelling}: {err}");
            assert!(err.contains("derives `Debug`"), "{spelling}: {err}");
            let _ = fs::remove_dir_all(&root);
        }
    }

    /// The path rule must not turn into a substring rule: a derive whose last
    /// segment merely contains `Debug`, or a path that only passes through a
    /// `Debug` module, is not `Debug`.
    #[test]
    fn a_derive_that_only_resembles_debug_does_not_fail_the_gate() {
        let root = tmp_root();
        let src = format!(
            "#[derive(Clone, PartialEq, my::DebugLike, Debug::Other)]\n{}",
            OK_SRC.trim_start()
        );
        write_with_src(&root, OK_INV_WITH_PROTECTION, &src);
        assert!(verify_privacy_inventory(&root).is_ok(), "expected ok");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_stale_debug_protection_fails_direction_b() {
        let root = tmp_root();
        // The registration names a type the file no longer declares.
        write_with_src(&root, OK_INV_WITH_PROTECTION, "pub struct NotTheRow {}");
        let err = verify_privacy_inventory(&root).unwrap_err();
        assert!(err.contains("CustomerRow"), "err: {err}");
        assert!(err.contains("no longer declared"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_debug_protection_naming_an_unknown_element_fails() {
        let root = tmp_root();
        let inv = OK_INV_WITH_PROTECTION.replace(
            "elements: [customer_email]",
            "elements: [customer_email, payer_msisdn]",
        );
        write_with_src(&root, &inv, OK_SRC);
        let err = verify_privacy_inventory(&root).unwrap_err();
        assert!(err.contains("payer_msisdn"), "err: {err}");
        assert!(err.contains("not in the inventory"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_debug_protection_naming_a_missing_file_fails() {
        let root = tmp_root();
        // No `backends/crates/vpay-db/src/customers.rs` is written at all.
        write(&root, OK_MIG, OK_INV_WITH_PROTECTION);
        let err = verify_privacy_inventory(&root).unwrap_err();
        assert!(err.contains("CustomerRow"), "err: {err}");
        assert!(err.contains("does not exist"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }
}

/// The security asset, data-flow, and control-evidence inventory (issue #150, EPIC #155, ADR-0034).
const SECURITY_INVENTORY: &str = "schemas/security-inventory.yaml";

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SecurityInventory {
    version: u32,
    metadata: SecurityMetadata,
    trust_boundaries: Vec<TrustBoundary>,
    deployable_services: Vec<DeployableService>,
    state_stores: Vec<StateStore>,
    secrets_and_credentials: Vec<SecretClass>,
    external_integrations: Vec<ExternalIntegration>,
    ci_cd_and_release: CiCdAndRelease,
    material_controls: Vec<MaterialControl>,
    known_security_gaps: Vec<SecurityGap>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SecurityMetadata {
    standard: String,
    issue: u32,
    epic: u32,
    adr: String,
    reference: String,
    updated: String,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct TrustBoundary {
    id: String,
    name: String,
    description: String,
    crossing_controls: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct DeployableService {
    id: String,
    name: String,
    path: String,
    #[serde(rename = "crate")]
    crate_name: Option<String>,
    kind: String,
    runtime: String,
    trust_tier: String,
    #[serde(default)]
    interfaces: Vec<ServiceInterface>,
    #[serde(default)]
    responsibilities: Vec<String>,
    #[serde(default)]
    upstream_apis: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ServiceInterface {
    name: String,
    surface: String,
    protocol: String,
    auth: String,
    purpose: String,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StateStore {
    id: String,
    name: String,
    #[serde(default)]
    engine: Option<String>,
    #[serde(default)]
    migrations_dir: Option<String>,
    #[serde(default)]
    driver: Option<String>,
    #[serde(default)]
    backing_store: Option<String>,
    #[serde(default)]
    table: Option<String>,
    #[serde(default)]
    tables: Option<Vec<String>>,
    #[serde(default)]
    implementation: Option<String>,
    #[serde(default)]
    adr: Option<String>,
    #[serde(default)]
    backup_runbook: Option<String>,
    #[serde(default)]
    backup_adr: Option<String>,
    #[serde(default)]
    encryption_at_rest: Option<String>,
    #[serde(default)]
    transport_encryption: Option<String>,
    #[serde(default)]
    invariants: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SecretClass {
    class: String,
    description: String,
    managed_in: String,
    #[serde(default)]
    config_keys: Vec<String>,
    #[serde(default)]
    cli_flags: Vec<String>,
    #[serde(default)]
    env_vars: Vec<String>,
    storage: String,
    #[serde(default)]
    algorithm: Option<String>,
    #[serde(default)]
    rotation_runbook: Option<String>,
    #[serde(default)]
    adr: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ExternalIntegration {
    id: String,
    name: String,
    party: String,
    direction: String,
    protocol: String,
    #[serde(default)]
    inbound_routes: Vec<String>,
    #[serde(default)]
    outbound_destinations: Vec<String>,
    #[serde(default)]
    security_controls: Vec<String>,
    #[serde(default)]
    data_elements: Vec<String>,
    #[serde(default)]
    threat_model: Option<String>,
    #[serde(default)]
    privacy_inventory_ref: Option<String>,
    #[serde(default)]
    adr: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CiCdAndRelease {
    pipeline_workflows: Vec<PipelineWorkflow>,
    container_artifacts: Vec<ContainerArtifact>,
    published_packages: Vec<PublishedPackage>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PipelineWorkflow {
    name: String,
    file: String,
    #[serde(default)]
    checks: Vec<String>,
    purpose: String,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ContainerArtifact {
    target: String,
    dockerfile: String,
    #[serde(default)]
    stage: Option<String>,
    #[serde(default)]
    security_attributes: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PublishedPackage {
    name: String,
    manifest: String,
    scope: String,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct MaterialControl {
    id: String,
    theme: String,
    name: String,
    implementation: String,
    #[serde(default)]
    implementation_paths: Vec<String>,
    evidence: String,
    #[serde(default)]
    evidence_paths: Vec<String>,
    #[serde(default)]
    evidence_tests: Vec<String>,
    status: String,
    #[serde(default)]
    related_gap: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SecurityGap {
    id: String,
    title: String,
    #[serde(default)]
    tracking_issue: Option<String>,
    #[serde(default)]
    tracking_document: Option<String>,
    description: String,
    status: String,
    #[serde(default)]
    related_control: Option<String>,
}

/// The configuration paths this gate accepts, mirroring the closed sets in
/// `vpay-config` (`Config`, `ProviderHost::credentials`, `MerchantClient`,
/// `Dashboard`, `ServiceClient`, `StaffAuth`, `StaffSso`). A rail or a deployment secret added there
/// must be added here in the same change; a misspelled key the inventory
/// invents is refused rather than silently believed.
const SECURITY_CONFIG_KEYS: [&str; 14] = [
    "privacy.lookup_audit_salt",
    "providers.mtn_momo.credentials.subscription_key",
    "providers.mtn_momo.credentials.api_key",
    "providers.mtn_momo.credentials.disbursement_subscription_key",
    "providers.mtn_momo.credentials.disbursement_api_key",
    "providers.orange_money.credentials.client_id",
    "providers.orange_money.credentials.client_secret",
    "providers.orange_money.credentials.merchant_key",
    "providers.notchpay.credentials.public_key",
    "providers.notchpay.credentials.private_key",
    "merchant_clients[].webhooks[].secrets",
    "staff_auth.password_pepper",
    "staff_auth.totp_encryption_key",
    "staff_auth.sso.client_secret",
];

const SECURITY_THEMES: [&str; 4] = ["Organizational", "People", "Physical", "Technological"];
const SECURITY_CONTROL_STATUSES: [&str; 3] = ["implemented", "partial", "gap"];
const SECURITY_GAP_STATUSES: [&str; 3] = ["open", "accepted", "closed"];
const SECURITY_DIRECTIONS: [&str; 3] = ["outbound_and_inbound", "inbound", "outbound"];

/// The last commit that holds vpay's long docs: the owner's decision of
/// 2026-12-03 took them out of the repository. An inventory path may name one of
/// those pages by its permalink at this commit.
const ARCHIVE_COMMIT: &str = "1deb2873dfda4398b2438dd5498b6264681b7d34";

/// [`ARCHIVE_COMMIT`]'s permalink prefix.
const ARCHIVE_URL: &str =
    "https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/";

/// The page an archive permalink names, or why it is not a docs page there.
///
/// `None` when `path` is not such a permalink.
fn archived_page(path: &str) -> Option<Result<&str, String>> {
    let page = path.strip_prefix(ARCHIVE_URL)?;
    Some(
        if page.starts_with("docs/") && page.ends_with(".md") && !page.contains("..") {
            Ok(page)
        } else {
            Err(format!(
                "is an archive permalink but not a docs page (expected {ARCHIVE_URL}docs/…/*.md)"
            ))
        },
    )
}

/// Whether `page` exists at [`ARCHIVE_COMMIT`], or `None` when this clone does
/// not have that commit (a shallow checkout) and so cannot tell.
fn archived_page_exists(root: &Path, page: &str) -> Option<bool> {
    let git = |spec: String| {
        std::process::Command::new("git")
            .args(["cat-file", "-e", &spec])
            .current_dir(root)
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };
    if !git(format!("{ARCHIVE_COMMIT}^{{commit}}")) {
        return None;
    }
    Some(git(format!("{ARCHIVE_COMMIT}:{page}")))
}

fn security_path_problem(root: &Path, label: &str, path: &str, problems: &mut Vec<String>) {
    if path.trim().is_empty() {
        problems.push(format!("{SECURITY_INVENTORY}: {label} is empty"));
    } else if let Some(page) = archived_page(path) {
        match page {
            Err(why) => problems.push(format!("{SECURITY_INVENTORY}: {label} `{path}` {why}")),
            Ok(page) => {
                if archived_page_exists(root, page) == Some(false) {
                    problems.push(format!(
                        "{SECURITY_INVENTORY}: {label} `{path}` does not exist at {ARCHIVE_COMMIT}"
                    ));
                }
            }
        }
    } else if !root.join(path).exists() {
        problems.push(format!(
            "{SECURITY_INVENTORY}: {label} `{path}` does not exist"
        ));
    }
}

fn security_package_name(manifest: &Path) -> Option<String> {
    let text = fs::read_to_string(manifest).ok()?;
    text.lines().find_map(|line| {
        line.trim()
            .strip_prefix("name = \"")
            .and_then(|rest| rest.strip_suffix('"'))
            .map(str::to_owned)
    })
}

fn security_control_id_is_valid(id: &str) -> bool {
    let Some(rest) = id.strip_prefix("A.") else {
        return false;
    };
    let mut parts = rest.split('.');
    let (Some(theme), Some(control), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !theme.is_empty()
        && theme.chars().all(|c| c.is_ascii_digit())
        && !control.is_empty()
        && control.chars().all(|c| c.is_ascii_digit())
}

fn security_test_name_exists(root: &Path, name: &str) -> bool {
    let needle = format!("fn {name}(");
    rust_sources(&root.join("backends"))
        .into_iter()
        .any(|path| {
            fs::read_to_string(path)
                .map(|text| text.contains(&needle))
                .unwrap_or(false)
        })
}

fn security_text_cites_issue(text: &str, needle: &str) -> bool {
    text.match_indices(needle).any(|(at, _)| {
        text.get(at + needle.len()..)
            .and_then(|rest| rest.chars().next())
            .is_none_or(|next| !next.is_ascii_digit())
    })
}

fn security_issue_number_referenced(root: &Path, number: u64) -> bool {
    let needle = format!("issues/{number}");
    fn walk(dir: &Path, needle: &str) -> bool {
        let Ok(entries) = fs::read_dir(dir) else {
            return false;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if walk(&path, needle) {
                    return true;
                }
            } else if path.extension().is_some_and(|e| e == "md")
                && fs::read_to_string(&path)
                    .is_ok_and(|text| security_text_cites_issue(&text, needle))
            {
                return true;
            }
        }
        false
    }
    // The roadmap lists every tracked gap since the docs pages that cited them
    // left the repository (the owner's decision of 2026-12-03).
    walk(&root.join("docs"), &needle)
        || fs::read_to_string(root.join("ROADMAP.md"))
            .is_ok_and(|text| security_text_cites_issue(&text, &needle))
}

fn verify_security_inventory(root: &Path) -> Result<(), String> {
    let inv_path = root.join(SECURITY_INVENTORY);
    let inv_text = fs::read_to_string(&inv_path)
        .map_err(|e| format!("{SECURITY_INVENTORY}: {e} (the inventory is mandatory)"))?;
    let inventory: SecurityInventory =
        serde_yaml_ng::from_str(&inv_text).map_err(|e| format!("{SECURITY_INVENTORY}: {e}"))?;
    if inventory.version != 1 {
        return Err(format!(
            "{SECURITY_INVENTORY}: unsupported version {} (this gate reads version 1)",
            inventory.version
        ));
    }

    let mut problems = Vec::new();

    // 1. Metadata and trust boundaries.
    let metadata = &inventory.metadata;
    if metadata.standard.trim().is_empty()
        || metadata.issue == 0
        || metadata.epic == 0
        || metadata.updated.len() != 10
        || !metadata.updated.chars().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                c == '-'
            } else {
                c.is_ascii_digit()
            }
        })
    {
        problems.push(format!(
            "{SECURITY_INVENTORY}: metadata needs a non-empty standard, positive issue/epic and \
             an updated date in YYYY-MM-DD form"
        ));
    }
    security_path_problem(root, "metadata.adr", &metadata.adr, &mut problems);
    security_path_problem(
        root,
        "metadata.reference",
        &metadata.reference,
        &mut problems,
    );

    let mut trust_tiers = BTreeSet::new();
    for boundary in &inventory.trust_boundaries {
        if !trust_tiers.insert(boundary.id.clone()) {
            problems.push(format!(
                "{SECURITY_INVENTORY}: duplicate trust boundary id `{}`",
                boundary.id
            ));
        }
        if boundary.name.trim().is_empty()
            || boundary.description.trim().is_empty()
            || boundary.crossing_controls.is_empty()
        {
            problems.push(format!(
                "{SECURITY_INVENTORY}: trust boundary `{}` needs a name, a description and at \
                 least one crossing control",
                boundary.id
            ));
        }
    }
    if trust_tiers.is_empty() {
        problems.push(format!(
            "{SECURITY_INVENTORY}: no trust boundaries are declared"
        ));
    }

    // 2. Deployable services: paths, crate names, tier references, interfaces.
    let mut service_ids = BTreeSet::new();
    for service in &inventory.deployable_services {
        if !service_ids.insert(service.id.clone()) {
            problems.push(format!(
                "{SECURITY_INVENTORY}: duplicate service id `{}`",
                service.id
            ));
        }
        security_path_problem(
            root,
            &format!("service `{}` path", service.id),
            &service.path,
            &mut problems,
        );
        if !trust_tiers.contains(&service.trust_tier) {
            problems.push(format!(
                "{SECURITY_INVENTORY}: service `{}` names unknown trust tier `{}`",
                service.id, service.trust_tier
            ));
        }
        if service.name.trim().is_empty()
            || service.kind.trim().is_empty()
            || service.runtime.trim().is_empty()
            || service.responsibilities.iter().any(|r| r.trim().is_empty())
            || service
                .upstream_apis
                .iter()
                .any(|api| api.trim().is_empty())
        {
            problems.push(format!(
                "{SECURITY_INVENTORY}: service `{}` has an empty name, kind, runtime, \
                 responsibility or upstream API",
                service.id
            ));
        }
        if let Some(crate_name) = &service.crate_name {
            let manifest = root.join(&service.path).join("Cargo.toml");
            if security_package_name(&manifest).as_deref() != Some(crate_name.as_str()) {
                problems.push(format!(
                    "{SECURITY_INVENTORY}: service `{}` names crate `{crate_name}`, but `{}` \
                     declares no such package",
                    service.id,
                    relative(root, &manifest)
                ));
            }
        }
        for interface in &service.interfaces {
            if interface.name.trim().is_empty()
                || interface.surface.trim().is_empty()
                || interface.protocol.trim().is_empty()
                || interface.auth.trim().is_empty()
                || interface.purpose.trim().is_empty()
            {
                problems.push(format!(
                    "{SECURITY_INVENTORY}: service `{}` has an interface with an empty field",
                    service.id
                ));
            }
        }
    }

    // 3. State stores: every table exists, and every live table is named.
    let db_columns = migrations_db_columns(root)?;
    let live_tables: BTreeSet<String> = db_columns.into_iter().map(|(t, _)| t).collect();
    let mut declared_tables: BTreeSet<String> = BTreeSet::new();
    let mut store_ids = BTreeSet::new();
    for store in &inventory.state_stores {
        if !store_ids.insert(store.id.clone()) {
            problems.push(format!(
                "{SECURITY_INVENTORY}: duplicate state store id `{}`",
                store.id
            ));
        }
        if store.name.trim().is_empty()
            || store.engine.as_deref().is_some_and(str::is_empty)
            || store.driver.as_deref().is_some_and(str::is_empty)
            || store.backing_store.as_deref().is_some_and(str::is_empty)
            || store
                .encryption_at_rest
                .as_deref()
                .is_some_and(str::is_empty)
            || store
                .transport_encryption
                .as_deref()
                .is_some_and(str::is_empty)
            || store.invariants.iter().any(|i| i.trim().is_empty())
        {
            problems.push(format!(
                "{SECURITY_INVENTORY}: state store `{}` has an empty descriptive field",
                store.id
            ));
        }
        if let Some(dir) = &store.migrations_dir
            && !root.join(dir).is_dir()
        {
            problems.push(format!(
                "{SECURITY_INVENTORY}: store `{}` names migrations directory `{dir}` which does \
                 not exist",
                store.id
            ));
        }
        if let Some(tables) = &store.tables {
            for table in tables {
                declared_tables.insert(table.clone());
                if !live_tables.contains(table) {
                    problems.push(format!(
                        "{SECURITY_INVENTORY}: store `{}` lists table `{table}` which no \
                         migration creates",
                        store.id
                    ));
                }
            }
        }
        if let Some(table) = &store.table {
            declared_tables.insert(table.clone());
            if !live_tables.contains(table) {
                problems.push(format!(
                    "{SECURITY_INVENTORY}: store `{}` references table `{table}` which no \
                     migration creates",
                    store.id
                ));
            }
        }
        for (label, path) in [
            ("implementation", store.implementation.as_deref()),
            ("adr", store.adr.as_deref()),
            ("backup runbook", store.backup_runbook.as_deref()),
            ("backup adr", store.backup_adr.as_deref()),
        ] {
            if let Some(path) = path {
                security_path_problem(
                    root,
                    &format!("store `{}` {label}", store.id),
                    path,
                    &mut problems,
                );
            }
        }
    }
    let unlisted: Vec<&String> = live_tables
        .iter()
        .filter(|table| !declared_tables.contains(*table))
        .collect();
    if !unlisted.is_empty() {
        problems.push(format!(
            "{SECURITY_INVENTORY}: these migrated tables are in no state store: {}",
            unlisted
                .iter()
                .map(|t| t.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }

    // 4. Secrets: recognised config paths, real runbooks, non-empty sources.
    let mut secret_classes = BTreeSet::new();
    for secret in &inventory.secrets_and_credentials {
        if !secret_classes.insert(secret.class.clone()) {
            problems.push(format!(
                "{SECURITY_INVENTORY}: duplicate secret class `{}`",
                secret.class
            ));
        }
        if secret.description.trim().is_empty()
            || secret.managed_in.trim().is_empty()
            || secret.storage.trim().is_empty()
        {
            problems.push(format!(
                "{SECURITY_INVENTORY}: secret class `{}` needs a description, managed_in and \
                 storage",
                secret.class
            ));
        }
        if secret.config_keys.is_empty()
            && secret.cli_flags.is_empty()
            && secret.env_vars.is_empty()
        {
            problems.push(format!(
                "{SECURITY_INVENTORY}: secret class `{}` names no config key, CLI flag or \
                 environment variable",
                secret.class
            ));
        }
        if secret.algorithm.as_deref().is_some_and(str::is_empty) {
            problems.push(format!(
                "{SECURITY_INVENTORY}: secret class `{}` has an empty algorithm",
                secret.class
            ));
        }
        for key in &secret.config_keys {
            if !SECURITY_CONFIG_KEYS.contains(&key.as_str()) {
                problems.push(format!(
                    "{SECURITY_INVENTORY}: secret class `{}` names config key `{key}`, which is \
                     not a path this gate recognizes in vpay-config",
                    secret.class
                ));
            }
        }
        for (label, path) in [
            ("rotation runbook", secret.rotation_runbook.as_deref()),
            ("adr", secret.adr.as_deref()),
        ] {
            if let Some(path) = path {
                security_path_problem(
                    root,
                    &format!("secret class `{}` {label}", secret.class),
                    path,
                    &mut problems,
                );
            }
        }
    }

    // 5. External integrations.
    let mut integration_ids = BTreeSet::new();
    for integration in &inventory.external_integrations {
        if !integration_ids.insert(integration.id.clone()) {
            problems.push(format!(
                "{SECURITY_INVENTORY}: duplicate integration id `{}`",
                integration.id
            ));
        }
        if !SECURITY_DIRECTIONS.contains(&integration.direction.as_str()) {
            problems.push(format!(
                "{SECURITY_INVENTORY}: integration `{}` has invalid direction `{}`",
                integration.id, integration.direction
            ));
        }
        if integration.name.trim().is_empty()
            || integration.party.trim().is_empty()
            || integration.protocol.trim().is_empty()
            || integration.security_controls.is_empty()
        {
            problems.push(format!(
                "{SECURITY_INVENTORY}: integration `{}` needs a name, party, protocol and at \
                 least one security control",
                integration.id
            ));
        }
        if integration
            .inbound_routes
            .iter()
            .any(|r| !r.starts_with('/'))
        {
            problems.push(format!(
                "{SECURITY_INVENTORY}: integration `{}` has an inbound route that is not a path",
                integration.id
            ));
        }
        if integration
            .outbound_destinations
            .iter()
            .chain(integration.data_elements.iter())
            .any(|value| value.trim().is_empty())
        {
            problems.push(format!(
                "{SECURITY_INVENTORY}: integration `{}` has an empty destination or data element",
                integration.id
            ));
        }
        for (label, path) in [
            ("threat model", integration.threat_model.as_deref()),
            (
                "privacy inventory",
                integration.privacy_inventory_ref.as_deref(),
            ),
            ("adr", integration.adr.as_deref()),
        ] {
            if let Some(path) = path {
                security_path_problem(
                    root,
                    &format!("integration `{}` {label}", integration.id),
                    path,
                    &mut problems,
                );
            }
        }
    }

    // 6. CI/CD, containers and published packages.
    let release = &inventory.ci_cd_and_release;
    for workflow in &release.pipeline_workflows {
        if workflow.name.trim().is_empty()
            || workflow.purpose.trim().is_empty()
            || workflow.checks.is_empty()
        {
            problems.push(format!(
                "{SECURITY_INVENTORY}: workflow `{}` needs a name, purpose and checks",
                workflow.file
            ));
        }
        security_path_problem(root, "pipeline workflow", &workflow.file, &mut problems);
        if !workflow.file.starts_with(".github/workflows/") {
            problems.push(format!(
                "{SECURITY_INVENTORY}: workflow `{}` is not under .github/workflows/",
                workflow.file
            ));
        }
    }
    for artifact in &release.container_artifacts {
        if artifact.target.trim().is_empty() || artifact.security_attributes.is_empty() {
            problems.push(format!(
                "{SECURITY_INVENTORY}: container artifact `{}` needs a target and security \
                 attributes",
                artifact.target
            ));
        }
        security_path_problem(
            root,
            &format!("container artifact `{}` dockerfile", artifact.target),
            &artifact.dockerfile,
            &mut problems,
        );
        if let Some(stage) = &artifact.stage {
            let text = fs::read_to_string(root.join(&artifact.dockerfile)).unwrap_or_default();
            if !text.contains(&format!("AS {stage}")) {
                problems.push(format!(
                    "{SECURITY_INVENTORY}: container artifact `{}` names stage `{stage}`, which \
                     `{}` does not declare",
                    artifact.target, artifact.dockerfile
                ));
            }
        }
    }
    for pkg in &release.published_packages {
        security_path_problem(
            root,
            &format!("published package `{}` manifest", pkg.name),
            &pkg.manifest,
            &mut problems,
        );
        if pkg.scope.trim().is_empty() {
            problems.push(format!(
                "{SECURITY_INVENTORY}: published package `{}` has an empty scope",
                pkg.name
            ));
        }
        let manifest = root.join(&pkg.manifest);
        let Ok(text) = fs::read_to_string(&manifest) else {
            continue;
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
            problems.push(format!(
                "{SECURITY_INVENTORY}: published package `{}` manifest `{}` is not JSON",
                pkg.name, pkg.manifest
            ));
            continue;
        };
        if json.get("name").and_then(serde_json::Value::as_str) != Some(pkg.name.as_str()) {
            problems.push(format!(
                "{SECURITY_INVENTORY}: published package `{}` manifest names `{}`",
                pkg.name,
                json.get("name")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("<none>")
            ));
        }
        if json.get("private").and_then(serde_json::Value::as_bool) == Some(true) {
            problems.push(format!(
                "{SECURITY_INVENTORY}: published package `{}` declares private: true",
                pkg.name
            ));
        }
    }

    // 7. Material controls: paths, cited tests, statuses and gap links.
    let gap_ids: BTreeSet<String> = inventory
        .known_security_gaps
        .iter()
        .map(|gap| gap.id.clone())
        .collect();
    let control_ids: BTreeSet<String> = inventory
        .material_controls
        .iter()
        .map(|control| control.id.clone())
        .collect();
    let mut seen_controls = BTreeSet::new();
    for control in &inventory.material_controls {
        if !security_control_id_is_valid(&control.id) {
            problems.push(format!(
                "{SECURITY_INVENTORY}: control id `{}` is not an Annex A identifier such as \
                 A.8.24",
                control.id
            ));
        }
        if !seen_controls.insert(control.id.clone()) {
            problems.push(format!(
                "{SECURITY_INVENTORY}: duplicate control id `{}`",
                control.id
            ));
        }
        if !SECURITY_THEMES.contains(&control.theme.as_str()) {
            problems.push(format!(
                "{SECURITY_INVENTORY}: control `{}` has invalid theme `{}`",
                control.id, control.theme
            ));
        }
        if !SECURITY_CONTROL_STATUSES.contains(&control.status.as_str()) {
            problems.push(format!(
                "{SECURITY_INVENTORY}: control `{}` has invalid status `{}`",
                control.id, control.status
            ));
        }
        if control.name.trim().is_empty()
            || control.implementation.trim().is_empty()
            || control.evidence.trim().is_empty()
        {
            problems.push(format!(
                "{SECURITY_INVENTORY}: control `{}` needs a name, implementation and evidence",
                control.id
            ));
        }
        if control.implementation_paths.is_empty() {
            problems.push(format!(
                "{SECURITY_INVENTORY}: control `{}` cites no implementation path",
                control.id
            ));
        }
        for path in &control.implementation_paths {
            security_path_problem(
                root,
                &format!("control `{}` implementation path", control.id),
                path,
                &mut problems,
            );
        }
        if control.evidence_paths.is_empty() && control.evidence_tests.is_empty() {
            problems.push(format!(
                "{SECURITY_INVENTORY}: control `{}` cites no evidence path or test",
                control.id
            ));
        }
        for path in &control.evidence_paths {
            security_path_problem(
                root,
                &format!("control `{}` evidence path", control.id),
                path,
                &mut problems,
            );
        }
        for test in &control.evidence_tests {
            if !security_test_name_exists(root, test) {
                problems.push(format!(
                    "{SECURITY_INVENTORY}: control `{}` cites test `{test}`, which no Rust source \
                     declares",
                    control.id
                ));
            }
        }
        match &control.related_gap {
            Some(gap) if !gap_ids.contains(gap) => problems.push(format!(
                "{SECURITY_INVENTORY}: control `{}` names unknown gap `{gap}`",
                control.id
            )),
            None if control.status == "gap" => problems.push(format!(
                "{SECURITY_INVENTORY}: control `{}` is a gap but names no related_gap",
                control.id
            )),
            _ => {}
        }
    }

    // 8. Known gaps: one live tracker, a known status, no dangling control link.
    let mut seen_gaps = BTreeSet::new();
    for gap in &inventory.known_security_gaps {
        if !seen_gaps.insert(gap.id.clone()) {
            problems.push(format!(
                "{SECURITY_INVENTORY}: duplicate gap id `{}`",
                gap.id
            ));
        }
        if !SECURITY_GAP_STATUSES.contains(&gap.status.as_str()) {
            problems.push(format!(
                "{SECURITY_INVENTORY}: gap `{}` has invalid status `{}`",
                gap.id, gap.status
            ));
        }
        if gap.title.trim().is_empty() || gap.description.trim().is_empty() {
            problems.push(format!(
                "{SECURITY_INVENTORY}: gap `{}` needs a title and a description",
                gap.id
            ));
        }
        match (&gap.tracking_issue, &gap.tracking_document) {
            (Some(url), None) => {
                let prefix = "https://github.com/vaam-apps/vpay/issues/";
                match url.strip_prefix(prefix).and_then(|n| n.parse::<u64>().ok()) {
                    Some(number)
                        if number > 0 && security_issue_number_referenced(root, number) => {}
                    Some(number) => problems.push(format!(
                        "{SECURITY_INVENTORY}: gap `{}` cites issue #{number}, which neither \
                         ROADMAP.md nor a document under docs/ references",
                        gap.id
                    )),
                    None => problems.push(format!(
                        "{SECURITY_INVENTORY}: gap `{}` tracking issue `{url}` is not a vpay issue \
                         URL",
                        gap.id
                    )),
                }
            }
            (None, Some(path)) => {
                security_path_problem(
                    root,
                    &format!("gap `{}` tracking document", gap.id),
                    path,
                    &mut problems,
                );
            }
            _ => problems.push(format!(
                "{SECURITY_INVENTORY}: gap `{}` must name exactly one of tracking_issue or \
                 tracking_document",
                gap.id
            )),
        }
        if let Some(control) = &gap.related_control
            && !control_ids.contains(control)
        {
            problems.push(format!(
                "{SECURITY_INVENTORY}: gap `{}` names unknown control `{control}`",
                gap.id
            ));
        }
    }

    if !problems.is_empty() {
        return Err(format!(
            "verify-security-inventory: {} problem(s):\n  - {}",
            problems.len(),
            problems.join("\n  - ")
        ));
    }

    let services = inventory.deployable_services.len();
    let stores = inventory.state_stores.len();
    let secrets = inventory.secrets_and_credentials.len();
    let controls = inventory.material_controls.len();
    let gaps = inventory.known_security_gaps.len();
    let tables = declared_tables.len();

    println!(
        "verify-security-inventory: ok — {services} service(s), {stores} state store(s), \
         {tables} table(s), {secrets} secret class(es), {controls} material control(s) and {gaps} \
         tracked gap(s) verified in {SECURITY_INVENTORY}"
    );
    Ok(())
}

#[cfg(test)]
mod test_security_inventory {
    use super::*;

    const MIGRATION: &str = "CREATE TABLE charges (id text PRIMARY KEY);\n\
                             CREATE TABLE jobs (id text PRIMARY KEY);\n";

    const INVENTORY: &str = r#"version: 1
metadata:
  standard: "ISO/IEC 27001:2022"
  issue: 150
  epic: 155
  adr: "docs/adr/0034.md"
  reference: "docs/reference/security.md"
  updated: "2026-10-26"
trust_boundaries:
  - id: tier_2_application
    name: "Application"
    description: "vpay-server"
    crossing_controls: ["authentication"]
deployable_services:
  - id: vpay_server
    name: "vpay API Server"
    path: "backends/apps/vpay-server"
    crate: "vpay-server"
    kind: "service_binary"
    runtime: "Rust"
    trust_tier: "tier_2_application"
    interfaces:
      - name: "merchant_api"
        surface: "/v1"
        protocol: "HTTP"
        auth: "Bearer"
        purpose: "API"
state_stores:
  - id: postgres_primary
    name: "PostgreSQL"
    migrations_dir: "backends/migrations"
    tables: [charges, jobs]
secrets_and_credentials:
  - class: mtn_momo_collection_credentials
    description: "MTN keys"
    managed_in: "vpay-config"
    config_keys: ["providers.mtn_momo.credentials.api_key"]
    storage: "environment"
    rotation_runbook: "docs/runbooks/rotate-rail-credentials.md"
external_integrations:
  - id: mtn_momo_rail
    name: "MTN MoMo"
    party: "MTN"
    direction: "outbound_and_inbound"
    protocol: "HTTPS"
    inbound_routes: ["/provider/mtn_momo/callback"]
    outbound_destinations: ["sandbox.momodeveloper.mtn.com"]
    security_controls: ["rustls"]
    data_elements: ["payer_phone_number"]
ci_cd_and_release:
  pipeline_workflows:
    - name: "CI"
      file: ".github/workflows/ci.yml"
      checks: ["cargo nextest"]
      purpose: "build"
  container_artifacts:
    - target: "vpay-server"
      dockerfile: "backends/Dockerfile"
      stage: "server"
      security_attributes: ["scratch"]
  published_packages:
    - name: "@vaam-apps/vpay-sdk"
      manifest: "sdks/nodejs/package.json"
      scope: "node"
material_controls:
  - id: "A.8.28"
    theme: "Technological"
    name: "Secure Coding"
    implementation: "clippy"
    implementation_paths: ["clippy.toml"]
    evidence: "a test"
    evidence_paths: ["docs/adr/0007.md"]
    evidence_tests: ["a_test_that_exists"]
    status: "implemented"
known_security_gaps:
  - id: "GAP-56"
    title: "lookup audit"
    tracking_issue: "https://github.com/vaam-apps/vpay/issues/56"
    description: "not built"
    status: "open"
    related_control: "A.8.28"
"#;

    fn write_fixture(root: &Path, inventory: &str) {
        let _ = fs::remove_dir_all(root);
        fs::create_dir_all(root.join("backends/migrations")).unwrap();
        fs::write(root.join("backends/migrations/0001_init.sql"), MIGRATION).unwrap();
        fs::create_dir_all(root.join("backends/apps/vpay-server")).unwrap();
        fs::write(
            root.join("backends/apps/vpay-server/Cargo.toml"),
            "[package]\nname = \"vpay-server\"\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("backends/crates/vpay-api/src")).unwrap();
        fs::write(
            root.join("backends/crates/vpay-api/src/lib.rs"),
            "fn a_test_that_exists() {}\n",
        )
        .unwrap();
        fs::create_dir_all(root.join(".github/workflows")).unwrap();
        fs::write(root.join(".github/workflows/ci.yml"), "name: ci\n").unwrap();
        fs::write(root.join("backends/Dockerfile"), "FROM scratch AS server\n").unwrap();
        fs::create_dir_all(root.join("sdks/nodejs")).unwrap();
        fs::write(
            root.join("sdks/nodejs/package.json"),
            "{\"name\":\"@vaam-apps/vpay-sdk\"}\n",
        )
        .unwrap();
        for path in [
            "docs/adr/0034.md",
            "docs/adr/0007.md",
            "docs/reference/security.md",
            "docs/runbooks/rotate-rail-credentials.md",
            "docs/status/gates.md",
        ] {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "see https://github.com/vaam-apps/vpay/issues/56\n").unwrap();
        }
        fs::write(root.join("clippy.toml"), "").unwrap();
        fs::create_dir_all(root.join("schemas")).unwrap();
        fs::write(root.join(SECURITY_INVENTORY), inventory).unwrap();
    }

    fn temp_root(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("vpay-sec-inv-{name}-{}", std::process::id()))
    }

    #[test]
    fn an_archive_permalink_names_a_docs_page_or_is_refused() {
        assert!(
            ARCHIVE_URL.contains(ARCHIVE_COMMIT),
            "one commit, spelled twice"
        );
        assert_eq!(
            archived_page("docs/flows/sdlc.md"),
            None,
            "a path is not a permalink"
        );
        let sdlc = format!("{ARCHIVE_URL}docs/flows/sdlc.md");
        assert_eq!(archived_page(&sdlc), Some(Ok("docs/flows/sdlc.md")));
        for refused in [
            format!("{ARCHIVE_URL}backends/Cargo.toml"),
            format!("{ARCHIVE_URL}docs/flows/"),
            format!("{ARCHIVE_URL}docs/../README.md"),
        ] {
            assert!(
                matches!(archived_page(&refused), Some(Err(_))),
                "{refused} must be refused"
            );
        }
    }

    #[test]
    fn an_archive_permalink_is_checked_against_the_archive_commit_when_the_clone_has_it() {
        let root = repo_root();
        if let Some(found) = archived_page_exists(&root, "docs/flows/sdlc.md") {
            assert!(found, "docs/flows/sdlc.md was at the archive commit");
            assert_eq!(
                archived_page_exists(&root, "docs/flows/no-such-page.md"),
                Some(false)
            );
        }
    }

    #[test]
    fn the_repository_security_inventory_passes() {
        let root = repo_root();
        verify_security_inventory(&root).expect("real security inventory must pass");
    }

    #[test]
    fn a_missing_inventory_fails() {
        let root = temp_root("missing");
        let _ = fs::remove_dir_all(&root);
        let _ = fs::create_dir_all(&root);
        let err = verify_security_inventory(&root).unwrap_err();
        assert!(err.contains("the inventory is mandatory"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_misspelt_field_is_refused_rather_than_ignored() {
        let root = temp_root("unknown-field");
        write_fixture(
            &root,
            &INVENTORY.replace("tables: [charges, jobs]", "tablez: [bogus]"),
        );
        let err = verify_security_inventory(&root).unwrap_err();
        assert!(
            err.contains("tablez") || err.contains("unknown field"),
            "err: {err}"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_table_no_migration_creates_is_refused() {
        let root = temp_root("stale-table");
        write_fixture(
            &root,
            &INVENTORY.replace("tables: [charges, jobs]", "tables: [charges, jobs, ghost]"),
        );
        let err = verify_security_inventory(&root).unwrap_err();
        assert!(err.contains("ghost"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_live_table_in_no_store_is_refused() {
        let root = temp_root("unlisted-table");
        write_fixture(
            &root,
            &INVENTORY.replace("tables: [charges, jobs]", "tables: [charges]"),
        );
        let err = verify_security_inventory(&root).unwrap_err();
        assert!(err.contains("jobs"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_invented_config_key_is_refused() {
        let root = temp_root("bad-config-key");
        write_fixture(
            &root,
            &INVENTORY.replace(
                "providers.mtn_momo.credentials.api_key",
                "rails.mtn_momo.api_key",
            ),
        );
        let err = verify_security_inventory(&root).unwrap_err();
        assert!(err.contains("rails.mtn_momo.api_key"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_missing_implementation_path_is_refused() {
        let root = temp_root("bad-implementation");
        write_fixture(
            &root,
            &INVENTORY.replace(
                "implementation_paths: [\"clippy.toml\"]",
                "implementation_paths: [\"nope.rs\"]",
            ),
        );
        let err = verify_security_inventory(&root).unwrap_err();
        assert!(err.contains("nope.rs"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_missing_test_name_is_refused() {
        let root = temp_root("bad-test");
        write_fixture(
            &root,
            &INVENTORY.replace("a_test_that_exists", "a_test_that_does_not"),
        );
        let err = verify_security_inventory(&root).unwrap_err();
        assert!(err.contains("a_test_that_does_not"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_gap_issue_no_document_cites_is_refused() {
        let root = temp_root("fabricated-gap");
        write_fixture(&root, &INVENTORY.replace("issues/56", "issues/999999"));
        let err = verify_security_inventory(&root).unwrap_err();
        assert!(err.contains("999999"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_issue_number_that_is_only_a_prefix_of_a_cited_one_is_refused() {
        let root = temp_root("issue-prefix");
        write_fixture(&root, &INVENTORY.replace("issues/56", "issues/5"));
        let err = verify_security_inventory(&root).unwrap_err();
        assert!(err.contains("#5"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_gap_without_a_related_gap_is_refused() {
        let root = temp_root("gap-control");
        let broken = INVENTORY.replace(
            "    status: \"implemented\"\nknown_security_gaps:",
            "    status: \"gap\"\nknown_security_gaps:",
        );
        write_fixture(&root, &broken);
        let err = verify_security_inventory(&root).unwrap_err();
        assert!(err.contains("related_gap"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_manifest_that_is_private_or_misnamed_is_refused() {
        let root = temp_root("bad-manifest");
        write_fixture(&root, INVENTORY);
        fs::write(
            root.join("sdks/nodejs/package.json"),
            "{\"name\":\"@vaam-apps/vpay-sdk\",\"private\":true}\n",
        )
        .unwrap();
        let err = verify_security_inventory(&root).unwrap_err();
        assert!(err.contains("private: true"), "err: {err}");
        let _ = fs::remove_dir_all(&root);
    }
}
/// The SHA-256 of `data`, lowercase hex — the same digest and spelling
/// `sha256sum` writes, so a manifest line can be checked by hand with
/// `sha256sum backends/migrations/*.sql`.
///
/// Deliberately NOT the SHA-384 `sqlx` stores in `_sqlx_migrations.checksum`:
/// this manifest is read by people and by `sha256sum`, and the two hashes are
/// kept distinct so nobody pastes one where the other belongs.
/// `docs/runbooks/migrations.md` carries the SHA-384 values, and
/// `the_0028_repair_in_the_runbook_is_the_checksum_a_fresh_database_stores`
/// (backends/tests/integration/tests/postgres_smoke.rs) pins them to a real
/// database.
fn sha256(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};

    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        // `write!` to a `String` is infallible; the `Result` is discarded
        // rather than unwrapped because `unwrap` is denied in this crate.
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// The `channel` value, read the way `.github/workflows/ci.yml` reads it.
///
/// Anchored at the start of the line because the workflow's `sed` is: a value
/// only this function could see is precisely the drift it exists to catch.
fn toolchain_channel(text: &str) -> Option<&str> {
    text.lines().find_map(|line| {
        line.strip_prefix("channel = \"")
            .and_then(|rest| rest.strip_suffix('"'))
    })
}

/// `(1-based line number, tag)` for every `FROM rust:<tag>` instruction,
/// comments excluded.
///
/// The keyword is matched case-insensitively because the daemon does: a
/// `from rust:1.0` would build, so a gate that only knew `FROM` would be one
/// a typo could walk past.
///
/// The comment filter is belt-and-braces and says so rather than pretending
/// otherwise: a `#` displaces the keyword by one character, so no comment can
/// be read as an instruction with or without it (measured — deleting it
/// leaves every test in `toolchain_tests` green). It stays because it states
/// the intent at the point a looser keyword match would need it.
fn rust_from_instructions(dockerfile: &str) -> Vec<(usize, &str)> {
    dockerfile
        .lines()
        .enumerate()
        .filter_map(|(index, line)| {
            let line = line.trim_start();
            if line.starts_with('#') {
                return None;
            }
            let (keyword, rest) = line.split_at_checked(4)?;
            if !keyword.eq_ignore_ascii_case("FROM") {
                return None;
            }
            let tag = rest.split_whitespace().next()?.strip_prefix("rust:")?;
            Some((index + 1, tag))
        })
        .collect()
}

/// Each line of `text`, paired with the nesting depth it *starts* at.
///
/// Depth counts `{` and `[` outside string literals, so a key written at
/// depth 1 is a top-level member of the manifest object and a key written at
/// depth 2 belongs to something nested inside it. Indentation is deliberately
/// not the rule: a manifest reindented by a formatter would still be read
/// correctly, and a `"private": true` buried inside another object still
/// would not be mistaken for the manifest's own.
fn depth_annotated(text: &str) -> Vec<(usize, &str)> {
    let mut depth = 0usize;
    let mut annotated = Vec::new();
    for line in text.lines() {
        annotated.push((depth, line));
        let mut in_string = false;
        let mut escaped = false;
        for ch in line.chars() {
            if escaped {
                escaped = false;
            } else if in_string && ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = !in_string;
            } else if !in_string && (ch == '{' || ch == '[') {
                depth += 1;
            } else if !in_string && (ch == '}' || ch == ']') {
                depth = depth.saturating_sub(1);
            }
        }
    }
    annotated
}

/// Whether `line` is the declaration of `key` — its first non-space
/// characters are `"key"` and a `:` follows.
fn declares(line: &str, key: &str) -> bool {
    let opener = format!("\"{key}\"");
    line.trim_start().starts_with(&opener) && line.contains(':')
}

/// The string value of a **top-level** JSON key, matched as text.
///
/// "Top level" is nesting depth, not indentation — see [`depth_annotated`].
/// A nested key of the same name is not returned; [`json_nested_string`] is
/// the one nested lookup this gate needs.
fn json_top_level_string<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    depth_annotated(text)
        .into_iter()
        .find(|(depth, line)| *depth == 1 && declares(line, key))
        .and_then(|(_, line)| line.split_once(':'))
        .and_then(|(_, rest)| quoted(rest))
}

/// Whether a top-level key is present at all, whatever its value's shape.
fn json_has_top_level_key(text: &str, key: &str) -> bool {
    depth_annotated(text)
        .into_iter()
        .any(|(depth, line)| depth == 1 && declares(line, key))
}

/// Whether a top-level key is present and literally `true`.
fn json_top_level_is_true(text: &str, key: &str) -> bool {
    depth_annotated(text).into_iter().any(|(depth, line)| {
        depth == 1
            && declares(line, key)
            && line
                .split_once(':')
                .is_some_and(|(_, v)| v.contains("true"))
    })
}

/// The string value of `outer.inner`, where `outer` is a top-level object.
///
/// Only members of *that* object are considered, so an `"access"` belonging
/// to some neighbouring object is not mistaken for `publishConfig`'s.
fn json_nested_string<'a>(text: &'a str, outer: &str, inner: &str) -> Option<&'a str> {
    let annotated = depth_annotated(text);
    let mut lines = annotated
        .iter()
        .skip_while(|(depth, line)| !(*depth == 1 && declares(line, outer)));
    let (_, opening) = lines.next()?;
    // The object may be written inline on its opening line, in which case
    // the value is on that line and there is nothing to scan for.
    if let Some(value) = opening
        .split_once(&format!("\"{inner}\"")[..])
        .and_then(|(_, rest)| rest.split_once(':'))
        .and_then(|(_, rest)| quoted(rest))
    {
        return Some(value);
    }
    for (depth, line) in lines {
        if *depth < 2 {
            return None;
        }
        if *depth == 2 && declares(line, inner) {
            return line.split_once(':').and_then(|(_, rest)| quoted(rest));
        }
    }
    None
}

/// The first double-quoted run in `rest`, without its quotes.
fn quoted(rest: &str) -> Option<&str> {
    let start = rest.find('"')? + 1;
    let end = rest[start..].find('"')? + start;
    Some(&rest[start..end])
}

/// Every directory that contains a tracked file, at every depth.
///
/// Git tracks files, never directories, so a link to `docs/runbooks/` has
/// nothing to match against unless the directories are derived. Derived from
/// the tracked list rather than read from the filesystem, for the same reason
/// the file set is: an empty directory left behind by a build is not part of
/// the repository, and a link into one is broken for everybody else.
fn ancestor_directories(tracked: &[String]) -> BTreeSet<String> {
    let mut dirs = BTreeSet::new();
    // The repository root, spelled the way [`resolve_against`] folds it: a
    // link written `[the repo](../)` from `docs/` resolves to no segments at
    // all, and the root is a directory like any other. Without this the gate
    // reports a correct link as broken, which is the failure direction that
    // gets a gate switched off.
    dirs.insert(String::new());
    for path in tracked {
        let mut current = path.as_str();
        while let Some((parent, _)) = current.rsplit_once('/') {
            if !dirs.insert(parent.to_owned()) {
                break;
            }
            current = parent;
        }
    }
    dirs
}

/// One link destination as written, and the line it was written on.
#[derive(Debug, PartialEq, Eq)]
struct DocLink {
    /// 1-based, so a failure can be pasted into an editor.
    line: usize,
    /// Exactly as written, before any fragment or `:line` suffix is stripped
    /// — a failure message must show the reader what is in their file, not
    /// what the checker made of it.
    target: String,
}

/// Every link destination in a Markdown document.
///
/// Inline links (`[text](target)`), images (`![alt](target)`) and reference
/// definitions (`[label]: target`), with fenced code blocks, HTML comments
/// and inline code spans masked out first — see [`mask_non_links`].
fn doc_links(text: &str) -> Vec<DocLink> {
    let masked = mask_non_links(text);
    let chars: Vec<char> = masked.chars().collect();
    let line_starts = line_start_indices(&chars);

    let mut links = inline_links(&chars, &line_starts);
    links.extend(reference_definitions(&masked));
    links
}

/// The index of the first character of each line, for [`line_of`].
fn line_start_indices(chars: &[char]) -> Vec<usize> {
    let mut starts = vec![0usize];
    for (i, c) in chars.iter().enumerate() {
        if *c == '\n' {
            starts.push(i + 1);
        }
    }
    starts
}

/// The 1-based line number containing character `index`.
fn line_of(line_starts: &[usize], index: usize) -> usize {
    line_starts.partition_point(|start| *start <= index)
}

/// Every `[text](destination)` — image or not — in already-masked text.
///
/// Scans for a balanced `[` … `]` immediately followed by `(`, rather than
/// for the two characters `](`: a stray `](` in prose is not a link, and a
/// gate that reports one teaches people to ignore it. The link *text* may
/// span lines (a formatter is free to wrap it); the destination may not,
/// which is CommonMark's own rule.
fn inline_links(chars: &[char], line_starts: &[usize]) -> Vec<DocLink> {
    let mut links = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        match chars.get(i) {
            Some('\\') => {
                i += 2;
                continue;
            }
            Some('[') => {
                if let Some(close) = matching_square_bracket(chars, i)
                    && chars.get(close + 1) == Some(&'(')
                    && let Some((target, end)) = link_destination(chars, close + 2)
                {
                    links.push(DocLink {
                        line: line_of(line_starts, close + 2),
                        target,
                    });
                    i = end;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    links
}

/// The index of the `]` that closes the `[` at `open`, honouring nesting and
/// backslash escapes. `None` if it is never closed.
fn matching_square_bracket(chars: &[char], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = open;
    while let Some(c) = chars.get(i) {
        match c {
            '\\' => i += 1,
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// The destination of an inline link whose `(` sits just before `from`, and
/// the index just past the closing `)`.
///
/// Both CommonMark spellings: bare (`(docs/x.md)`, parentheses balanced so
/// `(a(b).md)` survives) and angle-bracketed (`(<path with spaces>)`, which
/// is the only way to write a destination containing a space). An optional
/// `"title"` may follow. A newline inside the destination is not a link, so
/// the scan gives up rather than swallowing the rest of the paragraph.
fn link_destination(chars: &[char], from: usize) -> Option<(String, usize)> {
    let mut i = from;
    while matches!(chars.get(i), Some(' ' | '\t')) {
        i += 1;
    }

    let mut destination = String::new();
    if chars.get(i) == Some(&'<') {
        i += 1;
        loop {
            match chars.get(i) {
                None | Some('\n') => return None,
                Some('>') => {
                    i += 1;
                    break;
                }
                Some('\\') => {
                    destination.push(*chars.get(i + 1)?);
                    i += 2;
                }
                Some(c) => {
                    destination.push(*c);
                    i += 1;
                }
            }
        }
    } else {
        let mut depth = 0usize;
        loop {
            match chars.get(i) {
                None | Some('\n') => return None,
                Some('\\') => {
                    destination.push(*chars.get(i + 1)?);
                    i += 2;
                }
                Some('(') => {
                    depth += 1;
                    destination.push('(');
                    i += 1;
                }
                Some(')') => {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                    destination.push(')');
                    i += 1;
                }
                Some(c) if c.is_whitespace() => break,
                Some(c) => {
                    destination.push(*c);
                    i += 1;
                }
            }
        }
    }

    // Whatever follows the destination — whitespace, then at most a title —
    // has to end at the `)` that closes the link, or this was never one.
    loop {
        match chars.get(i) {
            Some(')') => return Some((destination, i + 1)),
            Some(c) if c.is_whitespace() && *c != '\n' => i += 1,
            Some(quote @ ('"' | '\'')) => {
                let quote = *quote;
                i += 1;
                loop {
                    match chars.get(i) {
                        None => return None,
                        Some('\\') => i += 2,
                        Some(c) if *c == quote => {
                            i += 1;
                            break;
                        }
                        _ => i += 1,
                    }
                }
            }
            _ => return None,
        }
    }
}

/// Every `[label]: destination` definition in already-masked text.
///
/// Line-based, because that is what a definition is: it has to start a line
/// (up to three spaces of indent, CommonMark's rule) and its destination runs
/// to the first whitespace or to the closing `>`.
fn reference_definitions(masked: &str) -> Vec<DocLink> {
    let mut links = Vec::new();
    for (index, raw) in masked.lines().enumerate() {
        let line = raw.trim_start();
        if raw.len() - line.len() > 3 || !line.starts_with('[') {
            continue;
        }
        let Some(label_end) = line.find("]:") else {
            continue;
        };
        let rest = line.get(label_end + 2..).unwrap_or_default().trim_start();
        let target = if let Some(angled) = rest.strip_prefix('<') {
            match angled.find('>') {
                Some(end) => angled.get(..end).unwrap_or_default(),
                None => continue,
            }
        } else {
            rest.split_whitespace().next().unwrap_or_default()
        };
        if !target.is_empty() {
            links.push(DocLink {
                line: index + 1,
                target: target.to_owned(),
            });
        }
    }
    links
}

/// Blank out every region of a Markdown document in which link syntax is not
/// link syntax, preserving line breaks and character positions so a line
/// number survives.
///
/// Three regions, masked in this order, and the order is the point:
///
/// 1. **Fenced code blocks.** A shell transcript that contains `[a](b)` is
///    not a link, and this repository's runbooks are mostly transcripts.
/// 2. **Inline code spans**, one line at a time. A backtick run only opens a
///    span if a run of the same length closes it *on the same line*: a
///    multi-line span is legal CommonMark, but honouring it here means one
///    stray backtick can blank the rest of a document, and a masker that
///    deletes too much makes this gate pass by finding nothing.
/// 3. **HTML comments**, and only when terminated, for the same reason: an
///    unclosed `<!--` is left as ordinary text rather than swallowing the
///    file.
///
/// # Three regions this does *not* mask, and the measurement behind that
///
/// [`fence_marker`]'s four-backtick clause exists because a mask that is
/// wrong in the too-much direction makes the gate pass by finding nothing.
/// Its siblings are wrong in the other direction — they leave code exposed as
/// prose, so a `[a](b)` inside one is checked and reported as broken when it
/// is not a link at all:
///
/// * **A fence inside a blockquote** (`> ```). [`fence_marker`] trims spaces
///   only, so the `>` stops it opening a block.
/// * **An indented code block** (four spaces, no fence). Deliberate as far as
///   it goes — `fence_marker` refuses more than three spaces of indent, so an
///   indented block cannot *open* one — but its contents are not masked.
/// * **HTML `<pre>`/`<code>` blocks**, which only [`mask_html_comments`] would
///   see and it looks for `<!--`.
///
/// None of the three is in the tree. Measured 2026-09-05, and these are the
/// commands to re-measure with, because "no false positives today" is a fact
/// with a date on it and not a property:
///
/// ```text
/// git grep -nE '^ {0,3}> *(```|~~~)' -- '*.md'   # blockquoted fences
/// git grep -nE '^ {4,}.*\]\('      -- '*.md'   # indented block with a link
/// git grep -n  '<pre'               -- '*.md'   # HTML code blocks
/// ```
fn mask_non_links(text: &str) -> String {
    mask_html_comments(&mask_code_spans(&mask_fenced_blocks(text)))
}

/// Replace the contents of every ```` ``` ````/`~~~` fenced block — and the
/// fence lines themselves — with spaces.
fn mask_fenced_blocks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut fence: Option<(char, usize)> = None;
    for line in text.split_inclusive('\n') {
        let marker = fence_marker(line);
        let inside = match (fence, marker) {
            (None, Some((c, len, _))) => {
                fence = Some((c, len));
                true
            }
            (Some((open_char, open_len)), Some((c, len, has_info)))
                if c == open_char && len >= open_len && !has_info =>
            {
                fence = None;
                true
            }
            (Some(_), _) => true,
            (None, None) => false,
        };
        if inside {
            out.extend(line.chars().map(|c| if c == '\n' { '\n' } else { ' ' }));
        } else {
            out.push_str(line);
        }
    }
    out
}

/// The fence character, its run length, and whether an info string follows,
/// if this line could open or close a fenced code block. Up to three spaces
/// of indent, three or more backticks or tildes.
///
/// The info-string flag is what keeps nested fences from unbalancing the
/// mask: CommonMark lets only a *bare* fence close a block, so a document
/// that quotes ```` ```rust ```` inside a longer fence does not end it three
/// lines early — and a mask that ended early would expose code as prose,
/// which is the direction that produces false failures.
///
/// # The clause that is not pedantry
///
/// CommonMark also says a backtick fence's info string may not itself
/// contain a backtick, and that clause is doing real work here.
/// `docs/status.md` line 69 begins
/// ```` ```` ```ignore ```` ```` — a four-backtick *code span* whose content
/// is a three-backtick fence, which is how this repository writes about
/// doctest fences. Read as an opening fence it never closes, and the mask
/// swallows 2 200 of that file's 2 268 lines: `verify-links` would have
/// reported `ok` while checking almost nothing in the most link-dense
/// document in the tree. Measured rather than reasoned about — the link
/// count went 591 → 672 when this clause was added, and
/// `a_backtick_run_whose_info_string_holds_backticks_opens_no_fence` fails
/// if it is taken out again.
fn fence_marker(line: &str) -> Option<(char, usize, bool)> {
    let trimmed = line.trim_start_matches(' ');
    if line.len() - trimmed.len() > 3 {
        return None;
    }
    let marker = trimmed.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let run = trimmed.chars().take_while(|c| *c == marker).count();
    let info = trimmed.get(run..).unwrap_or_default().trim();
    if run < 3 || (marker == '`' && info.contains('`')) {
        return None;
    }
    Some((marker, run, !info.is_empty()))
}

/// Replace every inline code span, delimiters included, with spaces.
fn mask_code_spans(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let chars: Vec<char> = line.chars().collect();
        let mut masked: Vec<char> = chars.clone();
        let mut i = 0usize;
        while i < chars.len() {
            if chars.get(i) != Some(&'`') {
                i += 1;
                continue;
            }
            let open_len = chars
                .get(i..)
                .map_or(0, |rest| rest.iter().take_while(|c| **c == '`').count());
            let mut j = i + open_len;
            let close = loop {
                match chars.get(j) {
                    None => break None,
                    Some('`') => {
                        let run = chars
                            .get(j..)
                            .map_or(0, |rest| rest.iter().take_while(|c| **c == '`').count());
                        if run == open_len {
                            break Some(j + run);
                        }
                        j += run;
                    }
                    Some(_) => j += 1,
                }
            };
            match close {
                Some(end) => {
                    for slot in masked.get_mut(i..end).into_iter().flatten() {
                        if *slot != '\n' {
                            *slot = ' ';
                        }
                    }
                    i = end;
                }
                None => i += open_len,
            }
        }
        out.extend(masked);
    }
    out
}

/// Replace every terminated `<!-- … -->` with spaces, across lines.
fn mask_html_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        let after = rest.get(start + 4..).unwrap_or_default();
        let Some(end) = after.find("-->") else {
            break;
        };
        out.push_str(rest.get(..start).unwrap_or_default());
        let comment = rest.get(start..start + 4 + end + 3).unwrap_or_default();
        out.extend(comment.chars().map(|c| if c == '\n' { '\n' } else { ' ' }));
        rest = rest.get(start + 4 + end + 3..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

/// The repository path a link destination points at, or `None` if this gate
/// does not resolve that kind of destination.
///
/// `None` for an empty destination, a pure `#anchor`, an `http(s)` URL and a
/// `mailto:` — see [`verify_links`] for why each is out of scope. Otherwise
/// the fragment and a trailing `:line` (or `:line:column`) suffix are removed
/// and percent escapes are decoded, because `docs/flows/errors.md#retry` and
/// `backends/crates/vpay-db/src/lib.rs:42` both name a file that either
/// exists or does not.
fn resolvable_path(target: &str) -> Option<String> {
    let target = target.trim();
    if target.is_empty() || target.starts_with('#') {
        return None;
    }
    let lower = target.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
    {
        return None;
    }

    let without_fragment = target.split('#').next().unwrap_or_default();
    let decoded = percent_decode(without_fragment);
    let path = strip_line_suffix(&decoded);
    (!path.is_empty()).then(|| path.to_owned())
}

/// `path` without a trailing `:42` or `:42:7`.
///
/// Editors and this repository's own prose cite a source location that way
/// (`src/lib.rs:42`), and the file is what a link checker can answer for.
fn strip_line_suffix(path: &str) -> &str {
    let once = strip_one_numeric_suffix(path);
    strip_one_numeric_suffix(once)
}

/// `path` without one trailing `:<digits>`, if it has one and something
/// precedes it.
fn strip_one_numeric_suffix(path: &str) -> &str {
    match path.rsplit_once(':') {
        Some((head, tail))
            if !head.is_empty() && !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) =>
        {
            head
        }
        _ => path,
    }
}

/// Decode `%XX` escapes. A malformed escape is left exactly as written — a
/// link that does not decode is a link that does not resolve, and showing the
/// author what they typed beats showing them a mangling of it.
fn percent_decode(target: &str) -> String {
    let bytes = target.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while let Some(byte) = bytes.get(i) {
        let decoded = (*byte == b'%')
            .then(|| {
                let hex = target.get(i + 1..i + 3)?;
                u8::from_str_radix(hex, 16).ok()
            })
            .flatten();
        match decoded {
            Some(value) => {
                out.push(value);
                i += 3;
            }
            None => {
                out.push(*byte);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| target.to_owned())
}

/// `target` resolved against the directory holding `from`, folded to a
/// repo-relative path. `None` if it climbs above the repository root, which
/// is broken in a way no path can name.
///
/// A leading `/` is read as repo-root-relative: that is what a reader of a
/// rendered document expects, and if the repository does not hold the path,
/// the gate fails on the resolved name either way.
fn resolve_against(from: &str, target: &str) -> Option<String> {
    let mut segments: Vec<&str> = Vec::new();
    if !target.starts_with('/')
        && let Some((dir, _)) = from.rsplit_once('/')
    {
        segments.extend(dir.split('/'));
    }
    for segment in target.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop()?;
            }
            other => segments.push(other),
        }
    }
    Some(segments.join("/"))
}

// ---------------------------------------------------------------------------
// verify-citations
// ---------------------------------------------------------------------------

/// Names this repository has been published under, for reading a GitHub URL
/// written before a rename.
///
/// The live name is asked of `gh` rather than hard-coded (see
/// [`github_repository`]); these are the historical ones, and they are here
/// because the tree contains URLs under all of them — the remote is
/// `vymalo/vpay`, `gh` resolves it to `vaam-apps/vpay`, and
/// `docs/flows/deployment.md` still links `vaam-store/vpay`, the name it had
/// before 2026-09-05. GitHub redirects all three to the same repository, so
/// treating them as one is not a convenience: an id under any of them is a
/// claim about *our* history and has to resolve.
const REPOSITORY_ALIASES: [&str; 3] = ["vaam-apps/vpay", "vaam-store/vpay", "vymalo/vpay"];

/// `(file, id)` pairs that look like citations and are deliberately not
/// claims.
///
/// Five entries, two ids, two findings.
///
/// **`39999999999`, three files — an invented run.** The Step 9
/// release-claims notes, their review, and this command's own notes all
/// record a mutation test in which a real run id was replaced by
/// `39999999999` to show that *nothing in the repository noticed*. That
/// finding is what this command exists to close, and a document cannot state
/// it without printing an id that does not exist. The first two carry a dated
/// note saying the gap is closed; the third is the record of closing it.
///
/// **`46733123454`, two files — not a run at all.** It is MTN MoMo's stock
/// sandbox test MSISDN, the auto-settling payer the live-sandbox runbook tells
/// an operator to type into checkout and the 2026-09-15 verification page
/// records having typed. It is eleven digits, standalone and not zero-padded,
/// so [`run_id_citations`] reads it as a run — the false failure that
/// function's doc comment predicted "stated rather than fixed" on 2026-09-05,
/// arrived in the tree on 2026-09-15, and left this command red on `master`
/// until 2026-10-22. The eleven-digit rule stays: narrowing it to a cue word
/// would stop checking every id after the first in a list, which is where a
/// wrong one hides. The runbook writes the number twice; one pair covers both
/// lines because the pair is per file.
///
/// A constant here rather than a marker in the prose, on purpose. A marker
/// (`<!-- verify-citations: ignore -->`) is invisible to a reader and can be
/// sprayed over a document by anyone who wants a gate to be quiet; a pair in
/// this array is a code change that shows up in review, and it is scoped to
/// one file, so the same eleven digits written anywhere else are still
/// checked.
const CITATIONS_THAT_ARE_NOT_CLAIMS: [(&str, &str); 5] = [
    ("docs/plans/exp6-notes/opus.md", "39999999999"),
    ("docs/plans/step9-notes/release-claims.md", "39999999999"),
    (
        "docs/plans/step9-notes/release-claims-review.md",
        "39999999999",
    ),
    ("docs/runbooks/live-sandbox-test.md", "46733123454"),
    ("docs/status/verification/2026-09-15.md", "46733123454"),
];

/// What a cited id names, and therefore which endpoint answers for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum CitationKind {
    /// A GitHub Actions workflow run.
    Run,
    /// A pull request. Resolved against `/pulls/{n}`, which 404s for a plain
    /// issue — so "PR #11" fails when 11 is an issue, which is the whole
    /// point of tracking the cue rather than lumping both together.
    Pull,
    /// An issue. Resolved against `/issues/{n}`, which answers for pull
    /// requests too, so an `#n` cited as an issue is satisfied either way.
    Issue,
}

impl CitationKind {
    /// The `gh api` path that resolves an id of this kind against the
    /// repository `gh` is pointed at.
    fn api_path(self, id: &str) -> String {
        match self {
            Self::Run => format!("repos/{{owner}}/{{repo}}/actions/runs/{id}"),
            Self::Pull => format!("repos/{{owner}}/{{repo}}/pulls/{id}"),
            Self::Issue => format!("repos/{{owner}}/{{repo}}/issues/{id}"),
        }
    }

    /// How the id is spelled back to a human in a report line.
    fn label(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Pull => "PR",
            Self::Issue => "issue",
        }
    }
}

/// One id a document cites as evidence.
#[derive(Debug, PartialEq, Eq)]
struct Citation {
    kind: CitationKind,
    id: String,
    /// 1-based line of the occurrence.
    line: usize,
}

/// Fail if a document cites a workflow run, pull request or issue id that
/// does not exist.
///
/// # Why this needs the network, and why it still must not be skippable
///
/// This repository's documents argue from evidence: "run `33929374661`
/// pushed four digests", "PR #31 reopened the event vocabulary". An id is
/// the strongest kind of claim a document here makes, because a reader can
/// check it — and the only thing that can check it is GitHub. So this is a
/// gate that needs the network, which makes it unfit for `cargo xtask ci` (a CI job
/// that fails when the API rate-limits is a job people learn to re-run
/// without reading). It is opt-in: `cargo xtask docs-check-citations`.
///
/// What it will **not** do is print "skipped" and exit 0. A check that
/// downgrades itself when its dependency is missing reports success for a
/// run in which nothing was checked, and that is indistinguishable, in a log,
/// from a run in which everything passed. Without `gh`, or without
/// authentication, this command fails and says which.
///
/// # What counts as a citation
///
/// * **A run:** any standalone eleven-digit number, and any
///   `actions/runs/<digits>` in a URL naming this repository. Eleven digits
///   rather than the word `run` followed by digits, and that is a deliberate
///   widening: this repository writes runs in comma-separated lists
///   (``Runs `33772512791`, `33784613048`, `33789060270` ``), where a
///   cue-word rule would check the first and ignore the rest — which is
///   exactly where a wrong id hides. Every eleven-digit number in tracked
///   Markdown is a run id except the ones [`CITATIONS_THAT_ARE_NOT_CLAIMS`]
///   names — an invented run in three mutation records and MTN's sandbox
///   test MSISDN in two documents; `sha-33929374661` and `339293746612` are
///   not standalone and do not count.
/// * **A pull request:** `#n` whose nearest preceding word is `PR`, `PRs`,
///   `pull`, `pulls` or `pull request(s)`, plus any `#n` continuing such a
///   run through nothing but separators (`PRs #16–#17`, `PR #27 and #28`);
///   and `pull/<n>` in a URL naming this repository.
/// * **An issue:** the same, cued by `issue`/`issues`, plus `issues/<n>` in a
///   URL naming this repository.
///
/// # What is deliberately not a citation
///
/// A cue is required because `#n` on its own is ambiguous in this tree and
/// resolving the ambiguous ones would fail the gate on correct prose:
/// `Order #42` and `Order #1234` are example payloads in the runbooks,
/// ``Commit `#7` `` and `(#1, CLI/env config)` number commits rather than
/// pull requests, and `AGENTS.md open question #4` numbers a question. A `#n`
/// that begins a line is a Markdown heading. `PKCS#8` and `authkestra#287`
/// are excluded by the character before the `#`: the second is a
/// cross-repository reference, and resolving one means knowing which
/// repository it belongs to — out of scope here, and better wrong-loudly
/// than wrong-quietly.
///
/// The cost of the cue rule, stated rather than hidden: an id cited *only*
/// without a cue is not checked. On 2026-09-05 that set is empty — every
/// bold `**#17**` in a historical record is also written
/// `PR #17` elsewhere in the same file, so every one is resolved.
fn verify_citations(root: &Path) -> Result<(), String> {
    verify_citations_via(root, GH)
}

/// The GitHub CLI this command shells out to. A constant so a test can pass a
/// name that is not on `PATH` and prove the "it never skips" paragraph above
/// is behaviour rather than prose — see
/// `a_missing_gh_fails_the_gate_rather_than_skipping`.
const GH: &str = "gh";

/// [`verify_citations`], with the CLI to shell out to named.
///
/// The seam exists for one test and is worth it: "fails rather than skips when
/// `gh` is missing" was the property with no guard on it when this command
/// landed, which is the shape of gap CLAUDE.md's "a skipped test is not a
/// passing test" is about. Every other caller uses [`GH`].
fn verify_citations_via(root: &Path, gh: &str) -> Result<(), String> {
    let repository = github_repository(root, gh)?;
    let mut aliases: Vec<String> = REPOSITORY_ALIASES.iter().map(|a| (*a).to_owned()).collect();
    aliases.push(repository.clone());

    let tracked = tracked_paths(root)?;
    let markdown: Vec<&String> = tracked.iter().filter(|p| p.ends_with(".md")).collect();

    // Deduped by (kind, id) so the API is asked once however often a document
    // repeats an id — `33929374661` appears eleven times in this tree.
    let mut cited: BTreeMap<(CitationKind, String), Vec<String>> = BTreeMap::new();
    for path in &markdown {
        let text = fs::read_to_string(root.join(path)).map_err(|e| format!("{path}: {e}"))?;
        for citation in claims_in(path, &text, &aliases) {
            cited
                .entry((citation.kind, citation.id))
                .or_default()
                .push(format!("{path}:{}", citation.line));
        }
    }

    let mut missing = Vec::new();
    for ((kind, id), sites) in &cited {
        let status = gh_status(root, gh, &kind.api_path(id))?;
        if status == 200 {
            println!(
                "  ok    {} {id} ({} citation(s))",
                kind.label(),
                sites.len()
            );
        } else {
            println!("  MISS  {} {id} — HTTP {status}", kind.label());
            missing.push(format!(
                "{} {id} does not exist (HTTP {status}), cited at {}",
                kind.label(),
                sites.join(", ")
            ));
        }
    }

    if !missing.is_empty() {
        return Err(format!(
            "{} cited id(s) do not exist in {repository}. A citation that does not \
             resolve is a false claim: strike it through with a dated correction \
             rather than replacing it with an id you have not checked.\n  - {}",
            missing.len(),
            missing.join("\n  - ")
        ));
    }

    println!(
        "verify-citations: ok — {} unique id(s) cited by {} markdown file(s) all resolve against {repository}",
        cited.len(),
        markdown.len()
    );
    Ok(())
}

/// The `owner/repo` `gh` resolves the current checkout to.
///
/// This is also the preflight: it is the call that fails when `gh` is absent,
/// unauthenticated, or pointed at a repository it cannot read, so every later
/// failure can be reported as what it is — a citation that does not exist —
/// rather than as an outage.
fn github_repository(root: &Path, gh: &str) -> Result<String, String> {
    let output = std::process::Command::new(gh)
        .args(["api", "repos/{owner}/{repo}", "--jq", ".full_name"])
        .current_dir(root)
        .output()
        .map_err(|e| {
            format!(
                "verify-citations needs the GitHub CLI and cannot run without it: {e}. \
                 Install `gh` and run `gh auth login`. This command never skips — a \
                 citation nothing resolved is a citation nothing checked."
            )
        })?;

    if !output.status.success() {
        return Err(format!(
            "`gh api repos/{{owner}}/{{repo}}` failed ({}): {}. Run `gh auth status`; \
             this command needs a token that can read this repository.",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    let name = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if name.is_empty() {
        return Err("`gh api repos/{owner}/{repo}` returned no repository name".to_owned());
    }
    Ok(name)
}

/// The HTTP status GitHub answers `path` with.
///
/// `gh api -i` rather than the exit code: the two answers this gate has to
/// tell apart — "that id does not exist" (404, a false claim, and the
/// failure) and "GitHub would not answer" (403, 429, 5xx, an outage) — are
/// both a non-zero exit. Anything that is not a 200 or a 404 stops the whole
/// command rather than being reported per id, because a rate-limited run
/// would otherwise report every remaining citation as missing and send
/// somebody to delete true claims.
fn gh_status(root: &Path, gh: &str, path: &str) -> Result<u16, String> {
    let output = std::process::Command::new(gh)
        .args(["api", "-i", path])
        .current_dir(root)
        .output()
        .map_err(|e| format!("running `gh api -i {path}`: {e}"))?;

    let head = String::from_utf8_lossy(&output.stdout);
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| {
            format!(
                "could not read a status line from `gh api -i {path}`: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )
        })?;

    classify_gh_status(path, status)
}

/// Which of GitHub's answers is a finding and which is an outage.
///
/// Pure, and separate from [`gh_status`], so the distinction this gate turns
/// on can be tested without the network: a 404 is the *finding* this command
/// exists to report (a cited id that does not exist), and everything else that
/// is not a 200 is an outage that must stop the run. Reporting a rate-limited
/// batch as "missing" would send somebody to delete true claims, which is the
/// worst thing this command could do.
fn classify_gh_status(path: &str, status: u16) -> Result<u16, String> {
    match status {
        200 | 404 => Ok(status),
        403 | 429 => Err(format!(
            "GitHub refused `{path}` with HTTP {status} — rate limited or out of scope \
             for this token. Nothing was concluded about the remaining citations; \
             re-run when the limit resets rather than treating them as unresolved."
        )),
        other => Err(format!("GitHub answered `{path}` with HTTP {other}")),
    }
}

/// Every citation in a document, with its 1-based line.
///
/// Unlike [`doc_links`], this reads the text as written — fenced blocks and
/// code spans included. An id inside a fence is still a claim: this
/// repository's runbooks cite evidence by pasting the command that produces
/// it (``gh run view `33929374661` ``), and the ids are almost always inside
/// backticks.
fn citations_in(text: &str, repository_aliases: &[String]) -> Vec<Citation> {
    let mut citations = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line_number = index + 1;
        for (kind, id) in repository_url_citations(line, repository_aliases) {
            citations.push(Citation {
                kind,
                id,
                line: line_number,
            });
        }
        for id in run_id_citations(line) {
            citations.push(Citation {
                kind: CitationKind::Run,
                id,
                line: line_number,
            });
        }
        for (kind, id) in hash_citations(line) {
            citations.push(Citation {
                kind,
                id,
                line: line_number,
            });
        }
    }
    citations
}

/// The citations in `path` that [`verify_citations`] resolves: every one
/// [`citations_in`] finds, less the pairs [`CITATIONS_THAT_ARE_NOT_CLAIMS`]
/// exempts for that file.
///
/// Separate from the loop so a test can prove the exemption is scoped to the
/// file it names without asking GitHub anything.
fn claims_in(path: &str, text: &str, repository_aliases: &[String]) -> Vec<Citation> {
    citations_in(text, repository_aliases)
        .into_iter()
        .filter(|citation| {
            !CITATIONS_THAT_ARE_NOT_CLAIMS
                .iter()
                .any(|(file, id)| *file == path && *id == citation.id)
        })
        .collect()
}

/// Citations written as a GitHub URL, but only when the URL names *this*
/// repository. `github.com/marcjazz/authkestra/issues/185` is somebody
/// else's tracker and resolving it here would ask GitHub the wrong question.
fn repository_url_citations(line: &str, aliases: &[String]) -> Vec<(CitationKind, String)> {
    let mut found = Vec::new();
    let mut rest = line;
    while let Some(at) = rest.find("github.com/") {
        let tail = rest.get(at + "github.com/".len()..).unwrap_or_default();
        rest = tail;
        let mut segments = tail.split('/');
        let (Some(owner), Some(repo)) = (segments.next(), segments.next()) else {
            continue;
        };
        if !aliases
            .iter()
            .any(|alias| *alias == format!("{owner}/{repo}"))
        {
            continue;
        }
        let kind = match segments.next() {
            Some("pull") => CitationKind::Pull,
            Some("issues") => CitationKind::Issue,
            Some("actions") if segments.next() == Some("runs") => CitationKind::Run,
            _ => continue,
        };
        let digits: String = segments
            .next()
            .unwrap_or_default()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if !digits.is_empty() {
            found.push((kind, digits));
        }
    }
    found
}

/// The number of digits a GitHub Actions run id has had for this
/// repository's whole history, and the width every id in this tree is
/// written at.
const RUN_ID_DIGITS: usize = 11;

/// Every standalone eleven-digit number on a line that could be a run id.
///
/// "Standalone" excludes a run that is part of a longer word, path or
/// dotted number: `sha-33929374661` names an image tag, `runs/33929374661`
/// is answered for by [`repository_url_citations`] (which knows *whose* run
/// it is), and a twelve-digit number is not a run id.
///
/// # The leading-zero clause, and the claim it replaces
///
/// This gate landed saying "every eleven-digit number in the tree is a run
/// id". Measured on 2026-09-05, that is true of tracked *Markdown* and false
/// of the tree: `01753401600` is a zero-padded webhook timestamp
/// (`backends/crates/vpay-worker/src/signing.rs:243`,
/// `sdks/rust/src/webhooks.rs:44`), `01700000100` is the same thing in
/// `sdks/nodejs/src/webhooks.test.ts:180`, and `33612345678` is a French
/// MSISDN in `frontends/apps/checkout/src/lib/msisdn.test.ts:32`. Only
/// Markdown is scanned, so none of them reaches this function today — but
/// `docs/flows/webhooks.md:5` already writes `t=1753401600` in prose, and the
/// zero-padded form is exactly what the SDK doc comment above warns about, so
/// one paste puts a timestamp in front of this pattern.
///
/// A GitHub Actions run id is a decimal integer and is never zero-padded, so
/// refusing a leading zero can only remove a false positive and can never
/// miss a real run. It does **not** rescue the MSISDN case: an eleven-digit
/// phone number written in a document is still looked up and reported
/// missing. That residue is stated rather than fixed, because narrowing to a
/// cue word is what this widening deliberately gave up — see
/// [`verify_citations`]. It stopped being hypothetical on 2026-09-15, when
/// MTN's sandbox test MSISDN `46733123454` entered two documents; those two
/// are exempt by name in [`CITATIONS_THAT_ARE_NOT_CLAIMS`], and the rule here
/// is unchanged, so the next phone number written in a document fails the
/// gate the same way and has to argue for its own pair in review.
fn run_id_citations(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut ids = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        if !chars.get(i).is_some_and(char::is_ascii_digit) {
            i += 1;
            continue;
        }
        let mut end = i;
        while chars.get(end).is_some_and(char::is_ascii_digit) {
            end += 1;
        }
        let before = i.checked_sub(1).and_then(|k| chars.get(k)).copied();
        let after = chars.get(end).copied();
        let attached_before =
            before.is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/' | '.'));
        let attached_after =
            after.is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/'));
        let zero_padded = chars.get(i) == Some(&'0');
        if end - i == RUN_ID_DIGITS && !attached_before && !attached_after && !zero_padded {
            ids.push(chars.get(i..end).unwrap_or_default().iter().collect());
        }
        i = end;
    }
    ids
}

/// Every `#n` on a line that a cue marks as a pull request or an issue.
///
/// See [`verify_citations`] for the rule and for what it deliberately does
/// not claim.
fn hash_citations(line: &str) -> Vec<(CitationKind, String)> {
    let chars: Vec<char> = line.chars().collect();
    let mut found = Vec::new();
    let mut previous: Option<(CitationKind, usize)> = None;
    let mut i = 0usize;
    while i < chars.len() {
        if chars.get(i) != Some(&'#') {
            i += 1;
            continue;
        }
        let mut end = i + 1;
        while chars.get(end).is_some_and(char::is_ascii_digit) {
            end += 1;
        }
        if end == i + 1 {
            i += 1;
            continue;
        }
        let before = i.checked_sub(1).and_then(|k| chars.get(k)).copied();
        let after = chars.get(end).copied();
        let attached_before = before.is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '/'));
        let attached_after = after.is_some_and(|c| c.is_alphanumeric() || matches!(c, '-' | '_'));
        let heading = chars
            .get(..i)
            .is_some_and(|prefix| prefix.iter().all(|c| c.is_whitespace()));
        if attached_before || attached_after || heading {
            i = end;
            continue;
        }

        let kind = continued_citation(&chars, previous, i)
            .or_else(|| cue_before(chars.get(..i).unwrap_or_default()));
        if let Some(kind) = kind {
            found.push((
                kind,
                chars.get(i + 1..end).unwrap_or_default().iter().collect(),
            ));
            previous = Some((kind, end));
        }
        i = end;
    }
    found
}

/// Characters that may sit between a cue word and the `#` it cues —
/// formatting and opening punctuation, nothing that carries meaning.
const CUE_SKIPPED: [char; 7] = ['(', '[', '{', '*', '_', '`', '~'];

/// The kind a `#n` at `hash` inherits from the citation before it, when the
/// two are separated by nothing but list punctuation.
///
/// `PRs #16–#17`, `PRs #23, #24` and `PR #27 and #28` all cite two pull
/// requests and carry one cue between them. Anything with a word other than
/// `and` in the gap — `PR #20) — the real Order #42` — is not a
/// continuation, which is what keeps a cue from bleeding down a line.
fn continued_citation(
    chars: &[char],
    previous: Option<(CitationKind, usize)>,
    hash: usize,
) -> Option<CitationKind> {
    let (kind, end) = previous?;
    let gap: String = chars.get(end..hash)?.iter().collect();
    let without_and = gap.to_lowercase().replace("and", " ");
    without_and
        .chars()
        .all(|c| {
            c.is_whitespace() || matches!(c, ',' | '&' | '+' | '–' | '—' | '-' | '/' | '*' | '`')
        })
        .then_some(kind)
}

/// The kind the word before a `#n` cues, if it cues one.
fn cue_before(prefix: &[char]) -> Option<CitationKind> {
    let word = trailing_word(prefix)?;
    match word.0.as_str() {
        "pr" | "prs" | "pull" | "pulls" => Some(CitationKind::Pull),
        "issue" | "issues" => Some(CitationKind::Issue),
        // `pull request #14` — the cue is two words, and only the second one
        // is adjacent.
        "request" | "requests" => match trailing_word(prefix.get(..word.1).unwrap_or_default()) {
            Some((previous, _)) if previous == "pull" => Some(CitationKind::Pull),
            _ => None,
        },
        _ => None,
    }
}

/// The last alphabetic word in `prefix`, lowercased, and the index at which
/// it starts — so a caller can ask for the word before it.
fn trailing_word(prefix: &[char]) -> Option<(String, usize)> {
    let mut end = prefix.len();
    while end > 0
        && prefix
            .get(end - 1)
            .is_some_and(|c| c.is_whitespace() || CUE_SKIPPED.contains(c))
    {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && prefix.get(start - 1).is_some_and(|c| c.is_alphabetic()) {
        start -= 1;
    }
    if start == end {
        return None;
    }
    Some((
        prefix
            .get(start..end)
            .unwrap_or_default()
            .iter()
            .collect::<String>()
            .to_lowercase(),
        start,
    ))
}

// ---------------------------------------------------------------------------
// verify-docs
// ---------------------------------------------------------------------------

/// The trees the report covers.
///
/// `sdks/rust`, `.xtask` and everything under `frontends/` are deliberately
/// outside it. These numbers exist to be compared against the baseline table
/// in `docs/plans/2026-09-03-step7-cleanup-rework.md` §"(a) Re-measured
/// baselines", which was measured over exactly these two trees; widening the
/// scope would make the before/after the step is judged on incomparable.
const DOC_REPORT_DIRS: [&str; 2] = ["backends/crates", "backends/apps"];

/// A production function at least this long is named in the report.
const LONG_FUNCTION_LINES: usize = 80;

/// How many worst-ratio files the report names.
const WORST_FILES: usize = 10;

/// Doc-comment lines against code lines, for one file or one crate.
#[derive(Debug, Default, Clone, Copy)]
struct DocCounts {
    /// Lines whose first non-space characters are `///` or `//!`.
    doc: usize,
    /// The part of `doc` inside a fenced block, delimiters included — a
    /// compiled example rather than prose.
    example: usize,
    /// Lines that are neither a doc comment, a `//` comment, nor blank.
    code: usize,
    /// Every non-doc line, blanks and `//` comments included — the design's
    /// own denominator, kept so the totals stay comparable with its table.
    other: usize,
    /// Lines whose first non-space characters are `//` but neither `///` nor
    /// `//!`: an in-file comment rather than documentation.
    ///
    /// [ADR-0016](../../docs/adr/0016-engineering-standards.md) standard 6
    /// asks for "fewer in-file comments", and this is the number that rule is
    /// about — `doc` is not, because a `///` line is the documentation the
    /// rule wants *more* of. Reported, never enforced, for the same reason
    /// the ratio above is: the cheapest way to pass a comment-volume gate is
    /// to delete the sentence that explained why, and this repository's
    /// comments are mostly that sentence.
    ///
    /// `/* … */` paragraphs are counted in neither this nor `code`:
    /// [`strip_block_comments`] blanks them before the count, so they land in
    /// `other` alone. There are none in the trees this report covers.
    comment: usize,
}

impl DocCounts {
    /// The half of `doc` that is prose: the number a comment budget is
    /// actually about.
    ///
    /// Splitting the two is not a refinement, it is the difference between a
    /// report that helps and one that lies. Step 7's whole doctest half turns
    /// prose into compiled examples — `vpay-core` went from 1019 prose lines
    /// to 803 while its total doc lines rose from 1043 to 1412, because 585
    /// of them are now examples `cargo xtask test-doc` runs. Measured on `doc`
    /// alone, doing exactly what the step asked for reads as a 31-point
    /// regression.
    fn prose(&self) -> usize {
        self.doc.saturating_sub(self.example)
    }
}

impl DocCounts {
    fn add(&mut self, rhs: DocCounts) {
        self.doc += rhs.doc;
        self.example += rhs.example;
        self.code += rhs.code;
        self.other += rhs.other;
        self.comment += rhs.comment;
    }
}

/// A production function of at least [`LONG_FUNCTION_LINES`] lines.
#[derive(Debug)]
struct LongFunction {
    line: usize,
    name: String,
    length: usize,
}

/// Everything the report knows about one file.
#[derive(Debug)]
struct FileReport {
    path: String,
    counts: DocCounts,
    long_functions: Vec<LongFunction>,
    ignore_fences: Vec<usize>,
    allows: Vec<(usize, String)>,
    /// `#[doc = include_str!("…")]` / `#![doc = include_str!("…")]` sites —
    /// documentation that lives in a `.md` file rather than in a module
    /// header (ADR-0016, standard 6).
    included_docs: usize,
}

/// Print the documentation report. **Never fails**, by construction.
///
/// Step 7's decision (4): the comment budget is a report, not a gate. A hard
/// ratio would put pressure on exactly the `# Errors` and `# Panics` sections
/// [ADR-0011](../../docs/adr/0011-error-modelling.md) and rustdoc depend on,
/// and the cheapest way to pass it would be to delete them. So this returns
/// nothing to fail on — `cargo xtask verify` runs it after the three gates and the
/// build cannot go red on a number printed here.
///
/// What it measures, per crate under [`DOC_REPORT_DIRS`], over `src/` only
/// (each crate's own `tests/` is a different kind of code and is skipped):
///
/// * doc-comment lines against code lines;
/// * **in-file comment lines against code lines, and the number of
///   `#[doc = include_str!]` modules** (both new 2026-09-05, both advisory).
///   [ADR-0016](../../docs/adr/0016-engineering-standards.md) standard 6 asks
///   for fewer in-file comments and for the long explanations to live in
///   `docs/reference/<crate>.md`; these two numbers are the baseline that
///   rule did not have. They are printed and **not** enforced, for the reason
///   the whole of `verify-docs` is not enforced: a comment-volume gate is
///   passed most cheaply by deleting the sentence that said why, and a
///   `include_str!` gate would be passed by moving a paragraph into a file
///   nobody links to. A number a human compares against last month's is worth
///   more here than a threshold a build fails on;
/// * functions of [`LONG_FUNCTION_LINES`] lines or more;
/// * ```` ```ignore ```` doctest fences — a doctest that is compiled by
///   nobody is a claim nothing checks, which is what `cargo xtask test-doc` exists
///   to stop;
/// * `#[allow]` / `#[expect]` in production code.
///
/// All four are measured on the part of a file *before* its first
/// `#[cfg(test)]` — see [`production_region`].
fn verify_docs(root: &Path) {
    println!(
        "verify-docs: a report, not a gate — it never fails a build (Step 7, decision 4).\n\
         \x20 scope: {} — `src/` only, each crate's own `tests/` excluded, and\n\
         \x20        everything from a file's first `#[cfg(test)]` onward excluded.\n\
         \x20 `code` counts lines that are neither a doc comment, a `//` comment, nor blank.",
        DOC_REPORT_DIRS.join(", ")
    );

    let mut crates: Vec<(String, Vec<FileReport>)> = Vec::new();
    for dir in DOC_REPORT_DIRS {
        let Ok(entries) = fs::read_dir(root.join(dir)) else {
            println!("verify-docs: WARNING — `{dir}` is not readable; it contributed nothing");
            continue;
        };
        let mut crate_dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        crate_dirs.sort();
        for crate_dir in crate_dirs {
            let name = crate_dir
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let mut files: Vec<FileReport> = rust_sources(&crate_dir)
                .into_iter()
                .filter(|path| path.components().any(|c| c.as_os_str() == "src"))
                .map(|path| {
                    let text = fs::read_to_string(&path).unwrap_or_default();
                    let region = production_region(&text);
                    FileReport {
                        path: relative(root, &path),
                        counts: count_doc_and_code(&region.raw),
                        long_functions: long_functions(&region.cleaned),
                        ignore_fences: ignore_fences(&region.raw),
                        allows: allow_sites(&region),
                        included_docs: included_doc_sites(&region.raw),
                    }
                })
                .collect();
            files.sort_by(|a, b| a.path.cmp(&b.path));
            if !files.is_empty() {
                crates.push((name, files));
            }
        }
    }

    if crates.is_empty() {
        println!(
            "verify-docs: WARNING — no crate sources were found under {}. This report \
             measured NOTHING; do not read its silence as a clean result.",
            DOC_REPORT_DIRS.join(" or ")
        );
        return;
    }

    print_ratio_table(&crates);
    print_comment_table(&crates);
    print_long_functions(&crates);
    print_ignore_fences(&crates);
    print_allow_sites(&crates);
}

/// `doc / code` as a percentage with one decimal, without floating point —
/// [ADR-0007](../../docs/adr/0007-lint-policy.md) denies float arithmetic
/// workspace-wide and a report is not an exception worth carving.
fn ratio_tenths(doc: usize, code: usize) -> usize {
    if code == 0 {
        return 0;
    }
    doc.saturating_mul(1000) / code
}

fn percent(tenths: usize) -> String {
    format!("{}.{}%", tenths / 10, tenths % 10)
}

fn print_ratio_table(crates: &[(String, Vec<FileReport>)]) {
    let mut total = DocCounts::default();
    let width = crates
        .iter()
        .map(|(name, _)| name.chars().count())
        .max()
        .unwrap_or(4)
        .max(5);
    println!("\ndoc-comment lines against code lines");
    println!(
        "  `prose` is what a comment budget is about; `ex` is doc lines inside a ``` fence,\n  \
         which `cargo xtask test-doc` compiles. `ratio` is prose/code — an example is not a comment."
    );
    println!(
        "  {:width$}  {:>7}  {:>7}  {:>7}  {:>8}",
        "crate", "prose", "ex", "code", "ratio"
    );
    for (name, files) in crates {
        let mut counts = DocCounts::default();
        for file in files {
            counts.add(file.counts);
        }
        total.add(counts);
        println!(
            "  {:width$}  {:>7}  {:>7}  {:>7}  {:>8}",
            name,
            counts.prose(),
            counts.example,
            counts.code,
            percent(ratio_tenths(counts.prose(), counts.code)),
        );
    }
    println!(
        "  {:width$}  {:>7}  {:>7}  {:>7}  {:>8}",
        "TOTAL",
        total.prose(),
        total.example,
        total.code,
        percent(ratio_tenths(total.prose(), total.code)),
    );
    println!(
        "  the same totals in the design's own convention, which predates the doctests and\n  \
         counts every doc line as prose (denominator = every non-doc line, blanks and `//`\n  \
         comments included): doc {} / code {} = {}",
        total.doc,
        total.other,
        percent(ratio_tenths(total.doc, total.other)),
    );

    let mut worst: Vec<&FileReport> = crates
        .iter()
        .flat_map(|(_, files)| files.iter())
        .filter(|file| file.counts.code > 0)
        .collect();
    worst.sort_by(|a, b| {
        ratio_tenths(b.counts.prose(), b.counts.code)
            .cmp(&ratio_tenths(a.counts.prose(), a.counts.code))
            .then_with(|| b.counts.prose().cmp(&a.counts.prose()))
    });
    println!("\n  the {WORST_FILES} files with the highest prose ratio");
    for file in worst.iter().take(WORST_FILES) {
        println!(
            "    {:>8}  {} (prose {} / ex {} / code {})",
            percent(ratio_tenths(file.counts.prose(), file.counts.code)),
            file.path,
            file.counts.prose(),
            file.counts.example,
            file.counts.code,
        );
    }
}

/// In-file comment volume and externalised-doc count, per crate.
///
/// A second table rather than two more columns on the first: that one is
/// about documentation, this one is about the two habits ADR-0016 standard 6
/// names, and reading them together is how "we deleted 200 comments" gets
/// mistaken for progress when the doc ratio fell with it.
///
/// **Advisory. Nothing here can fail a build**, and `verify-docs` returns
/// nothing for a caller to fail on — see [`verify_docs`].
fn print_comment_table(crates: &[(String, Vec<FileReport>)]) {
    let width = crates
        .iter()
        .map(|(name, _)| name.chars().count())
        .max()
        .unwrap_or(4)
        .max(5);
    println!("\nin-file comments against code lines, and externalised module docs");
    println!(
        "  `comment` counts `//` lines that are neither `///` nor `//!` — the in-file kind\n  \
         ADR-0016 standard 6 asks for fewer of. `include_str` counts modules whose docs live\n  \
         in a `.md` file. Both are reported and neither is a gate."
    );
    println!(
        "  {:width$}  {:>8}  {:>7}  {:>8}  {:>11}",
        "crate", "comment", "code", "ratio", "include_str"
    );
    let mut total = DocCounts::default();
    let mut total_included = 0usize;
    for (name, files) in crates {
        let mut counts = DocCounts::default();
        let mut included = 0usize;
        for file in files {
            counts.add(file.counts);
            included += file.included_docs;
        }
        total.add(counts);
        total_included += included;
        println!(
            "  {:width$}  {:>8}  {:>7}  {:>8}  {:>11}",
            name,
            counts.comment,
            counts.code,
            percent(ratio_tenths(counts.comment, counts.code)),
            included,
        );
    }
    println!(
        "  {:width$}  {:>8}  {:>7}  {:>8}  {:>11}",
        "TOTAL",
        total.comment,
        total.code,
        percent(ratio_tenths(total.comment, total.code)),
        total_included,
    );
}

fn print_long_functions(crates: &[(String, Vec<FileReport>)]) {
    let mut all: Vec<(&FileReport, &LongFunction)> = crates
        .iter()
        .flat_map(|(_, files)| files.iter())
        .flat_map(|file| file.long_functions.iter().map(move |f| (file, f)))
        .collect();
    all.sort_by_key(|(_, func)| std::cmp::Reverse(func.length));
    println!(
        "\nproduction functions of {LONG_FUNCTION_LINES} lines or more ({})",
        all.len()
    );
    for (file, func) in &all {
        println!(
            "  {:>4}  {}:{}  fn {}",
            func.length, file.path, func.line, func.name
        );
    }
}

fn print_ignore_fences(crates: &[(String, Vec<FileReport>)]) {
    let sites: Vec<String> = crates
        .iter()
        .flat_map(|(_, files)| files.iter())
        .flat_map(|file| {
            file.ignore_fences
                .iter()
                .map(move |line| format!("{}:{line}", file.path))
        })
        .collect();
    println!(
        "\n```ignore doctest fences ({}) — an example nothing compiles",
        sites.len()
    );
    for site in &sites {
        println!("  {site}");
    }
}

fn print_allow_sites(crates: &[(String, Vec<FileReport>)]) {
    let sites: Vec<String> = crates
        .iter()
        .flat_map(|(_, files)| files.iter())
        .flat_map(|file| {
            file.allows
                .iter()
                .map(move |(line, text)| format!("{}:{line}  {text}", file.path))
        })
        .collect();
    println!(
        "\n#[allow] / #[expect] in production code ({})",
        sites.len()
    );
    for site in &sites {
        println!("  {site}");
    }
}

/// The part of a file that ships, in two spellings of the same characters.
#[derive(Debug)]
struct Region {
    /// As written — the only form in which a doc comment is still visible.
    raw: String,
    /// Comments and literals blanked, one space per character removed, so a
    /// position in `cleaned` is the same position in `raw`.
    cleaned: String,
}

/// The part of a file that ships: everything before its first `#[cfg(test)]`.
///
/// Deliberately cruder than [`strip_cfg_test_items`], which this file's three
/// *gates* use. This report prints `path:line` for everything it finds, and a
/// scanner that deleted test items out of the middle of a file would renumber
/// every line after them — so each printed line would point somewhere else.
/// Truncating at the first one keeps the numbers real, and costs nothing in
/// this workspace, where tests are written at the end of the file.
///
/// The search runs over [`strip_code_noise`]'s output, not the source: three
/// files in `vpay-worker` and `vpay-worker-bin` *discuss* `#[cfg(test)]` in
/// their module headers, and a scan over raw text stopped at the sentence —
/// dropping `poll_charge`, `run_loop` and both `#[expect]`s out of the first
/// version of this report. That is the failure mode the report exists to
/// avoid, arriving through the report itself.
///
/// The predicate rules are [`match_cfg_test`]'s: `#[cfg(any(test, …))]`
/// truncates, `#[cfg(not(test))]` (the production-only spelling) does not.
fn production_region(text: &str) -> Region {
    let raw: Vec<char> = text.chars().collect();
    let cleaned: Vec<char> = strip_code_noise(text).chars().collect();
    let mut cut = raw.len();
    let mut i = 0usize;
    while i < cleaned.len() {
        if match_cfg_test(&cleaned, i).is_some() {
            cut = i;
            break;
        }
        i += 1;
    }
    Region {
        raw: raw.get(..cut).unwrap_or_default().iter().collect(),
        cleaned: cleaned.get(..cut).unwrap_or_default().iter().collect(),
    }
}

/// Count doc lines, the fenced-example part of them, and code lines in a
/// production region.
///
/// Block comments are removed first (line breaks intact), so a `/* … */`
/// paragraph counts as neither doc nor code — it is prose either way, and
/// counting it as code would make a file look *better* the more of it there
/// is.
///
/// A doc line inside a ```` ``` ```` fence counts as an example, delimiters
/// included, and the fence state resets at the first non-doc line so an
/// unclosed fence in one item cannot swallow the next one's prose.
fn count_doc_and_code(region: &str) -> DocCounts {
    let visible = strip_block_comments(region);
    let mut counts = DocCounts::default();
    let mut in_fence = false;
    for line in visible.lines() {
        let trimmed = line.trim_start();
        let Some(body) = trimmed
            .strip_prefix("///")
            .or_else(|| trimmed.strip_prefix("//!"))
        else {
            in_fence = false;
            counts.other += 1;
            if trimmed.starts_with("//") {
                counts.comment += 1;
            } else if !trimmed.is_empty() {
                counts.code += 1;
            }
            continue;
        };
        counts.doc += 1;
        let fence = body.trim_start().starts_with("```");
        if in_fence || fence {
            counts.example += 1;
        }
        if fence {
            in_fence = !in_fence;
        }
    }
    counts
}

/// Every function in a production region that is [`LONG_FUNCTION_LINES`] or
/// longer, measured from its `fn` line through its closing brace inclusive.
///
/// Comments and string literals are blanked first ([`strip_code_noise`]),
/// because a `format!` body containing `{` is what makes a naive brace-depth
/// scan report a function that runs to the end of the file.
fn long_functions(cleaned: &str) -> Vec<LongFunction> {
    let chars: Vec<char> = cleaned.chars().collect();
    let mut out = Vec::new();
    let mut line = 1usize;
    let mut i = 0usize;
    while let Some(&c) = chars.get(i) {
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if is_fn_keyword(&chars, i)
            && let Some(found) = function_at(&chars, i, line)
            && found.length >= LONG_FUNCTION_LINES
        {
            out.push(found);
        }
        i += 1;
    }
    out
}

/// Whether the `fn` keyword — not an identifier containing it — starts at `i`.
fn is_fn_keyword(chars: &[char], i: usize) -> bool {
    if chars.get(i) != Some(&'f') || chars.get(i + 1) != Some(&'n') {
        return false;
    }
    if i > 0 && chars.get(i - 1).is_some_and(|c| is_ident_char(*c)) {
        return false;
    }
    !chars.get(i + 2).is_some_and(|c| is_ident_char(*c))
}

/// The function whose `fn` keyword starts at `start`, if it has a body.
///
/// `None` for a declaration without one (a trait method's signature, an
/// `extern` block): those end at a `;` reached outside every bracket, and a
/// scan that took the *next* `{` in the file would attribute the following
/// item's body to them. The bracket depth is tracked for the same reason a
/// `;` cannot be trusted naively — `fn f(buf: [u8; 4])` carries one inside
/// its own signature.
fn function_at(chars: &[char], start: usize, start_line: usize) -> Option<LongFunction> {
    let mut i = start + 2;
    while chars.get(i).is_some_and(|c| c.is_whitespace()) {
        i += 1;
    }
    let name: String = chars
        .get(i..)?
        .iter()
        .take_while(|c| is_ident_char(**c))
        .collect();
    if name.is_empty() {
        return None;
    }

    let mut braces = 0usize;
    let mut parens = 0usize;
    let mut brackets = 0usize;
    let mut opened = false;
    let mut lines_spanned = 0usize;
    let mut j = start;
    while let Some(&c) = chars.get(j) {
        match c {
            '\n' => lines_spanned += 1,
            '(' => parens += 1,
            ')' => parens = parens.saturating_sub(1),
            '[' => brackets += 1,
            ']' => brackets = brackets.saturating_sub(1),
            '{' => {
                braces += 1;
                opened = true;
            }
            '}' => {
                braces = braces.saturating_sub(1);
                if opened && braces == 0 {
                    return Some(LongFunction {
                        line: start_line,
                        name,
                        length: lines_spanned + 1,
                    });
                }
            }
            ';' if !opened && parens == 0 && brackets == 0 => return None,
            _ => {}
        }
        j += 1;
    }
    None
}

/// The 1-based lines carrying a ```` ```ignore ```` doctest fence.
///
/// Only doc-comment lines are read: a fence quoted in an ordinary `//`
/// comment compiles nothing and promises nothing. The info string is split on
/// commas and whitespace, so ```` ```rust,ignore ```` counts too.
fn ignore_fences(region: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for (index, line) in region.lines().enumerate() {
        let trimmed = line.trim_start();
        if !trimmed.starts_with("///") && !trimmed.starts_with("//!") {
            continue;
        }
        let Some((_, info)) = trimmed.split_once("```") else {
            continue;
        };
        if info
            .split(|c: char| c == ',' || c.is_whitespace())
            .any(|token| token == "ignore")
        {
            out.push(index + 1);
        }
    }
    out
}

/// How many `#[doc = include_str!(…)]` / `#![doc = include_str!(…)]`
/// attributes a production region carries.
///
/// Counted on the raw region, not the cleaned one: the attribute's argument
/// is a string literal, and [`strip_code_noise`] blanks literals. Both the
/// inner (`#!`) and outer (`#`) spellings count — a module doc is written
/// with the first, an item doc with the second, and standard 6 is about the
/// documentation moving to a `.md` file either way.
fn included_doc_sites(region: &str) -> usize {
    region
        .match_indices("doc = include_str!")
        .filter(|(i, _)| {
            region
                .get(..*i)
                .and_then(|before| before.chars().next_back())
                .is_some_and(|c| c == '[')
        })
        .count()
}

/// Every `#[allow]` / `#[expect]` in a production region, with its line.
///
/// Read off the comment- and literal-stripped text so an attribute *quoted*
/// in a doc comment (this file does it twice) or built inside a macro's
/// string is not counted, then reported from the original line so the message
/// shows what was actually written.
///
/// **`#[cfg_attr(<cfg>, allow(…))]` counts too, added 2026-09-11, and the
/// hole it closes was found rather than imagined.** `vpay-db`'s
/// `mod search_payment_intents` is declared under
/// `#[cfg_attr(not(test), allow(dead_code, reason = "…"))]`, which silences
/// `dead_code` in every shipping build exactly as a bare `#[allow]` would —
/// and matched none of the four needles below, so the report printed six
/// sites while seven existed. That is the one failure this report cannot
/// afford: a silenced lint that the list of silenced lints does not
/// mention. The lint name is looked for in the *whole* attribute
/// ([`attribute_text`] rejoins the six lines rustfmt wraps this one over)
/// and in its cleaned spelling, so a `cfg_attr` carrying `serde`, `doc` or
/// anything else is still not counted.
fn allow_sites(region: &Region) -> Vec<(usize, String)> {
    let cleaned: Vec<&str> = region.cleaned.lines().collect();
    let raw: Vec<&str> = region.raw.lines().collect();
    let mut out = Vec::new();
    for (index, line) in cleaned.iter().enumerate() {
        let direct = ["#[allow(", "#[expect(", "#![allow(", "#![expect("]
            .iter()
            .any(|needle| line.contains(needle));
        let conditional = !direct
            && ["#[cfg_attr(", "#![cfg_attr("]
                .iter()
                .any(|needle| line.contains(needle))
            && {
                let whole = attribute_text(&cleaned, index);
                whole.contains("allow(") || whole.contains("expect(")
            };
        if direct || conditional {
            out.push((index + 1, attribute_text(&raw, index)));
        }
    }
    out
}

/// The attribute at `raw[index]`, joined across the lines rustfmt wrapped it
/// over.
///
/// Every `#[expect(...)]` in `vpay-worker` carries a `reason = "..."` long
/// enough that rustfmt breaks the attribute over four lines, and reporting
/// the first of them prints `#[expect(` — the one part that says nothing
/// about which lint was silenced or why.
fn attribute_text(raw: &[&str], index: usize) -> String {
    let mut text = String::new();
    for offset in 0..6usize {
        let Some(line) = raw.get(index + offset) else {
            break;
        };
        if offset > 0 {
            text.push(' ');
        }
        text.push_str(line.trim());
        let opens = text.matches('(').count() + text.matches('[').count();
        let closes = text.matches(')').count() + text.matches(']').count();
        if opens <= closes {
            break;
        }
    }
    text.chars().take(120).collect()
}

/// Blank out comments and every literal, keeping each line break in place.
///
/// Line count and line numbers are preserved exactly — the report prints
/// them — so everything removed is replaced by spaces rather than deleted.
/// Raw strings (`r#"…"#`) are handled because `vpay-db` writes SQL in them,
/// and lifetimes are told apart from `char` literals because `'a` is not an
/// unterminated `'`.
fn strip_code_noise(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while let Some(&c) = chars.get(i) {
        // A line comment: blanked to the end of its line.
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while chars.get(i).is_some_and(|c| *c != '\n') {
                out.push(' ');
                i += 1;
            }
            continue;
        }
        // A block comment, nesting as Rust's do.
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            let mut depth = 1usize;
            out.push_str("  ");
            i += 2;
            while let Some(&inner) = chars.get(i) {
                if inner == '/' && chars.get(i + 1) == Some(&'*') {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                    continue;
                }
                if inner == '*' && chars.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                    continue;
                }
                out.push(if inner == '\n' { '\n' } else { ' ' });
                i += 1;
            }
            continue;
        }
        // A raw string: `r`, any number of `#`, then the quote.
        if c == 'r' && !(i > 0 && chars.get(i - 1).is_some_and(|p| is_ident_char(*p))) {
            let mut hashes = 0usize;
            let mut j = i + 1;
            while chars.get(j) == Some(&'#') {
                hashes += 1;
                j += 1;
            }
            if chars.get(j) == Some(&'"') {
                out.push_str(&" ".repeat(j - i + 1));
                i = j + 1;
                while let Some(&inner) = chars.get(i) {
                    if inner == '"' && (0..hashes).all(|k| chars.get(i + 1 + k) == Some(&'#')) {
                        out.push_str(&" ".repeat(hashes + 1));
                        i += hashes + 1;
                        break;
                    }
                    out.push(if inner == '\n' { '\n' } else { ' ' });
                    i += 1;
                }
                continue;
            }
        }
        // An ordinary string, escapes and all.
        if c == '"' {
            out.push(' ');
            i += 1;
            let mut escaped = false;
            while let Some(&inner) = chars.get(i) {
                out.push(if inner == '\n' { '\n' } else { ' ' });
                i += 1;
                if escaped {
                    escaped = false;
                } else if inner == '\\' {
                    escaped = true;
                } else if inner == '"' {
                    break;
                }
            }
            continue;
        }
        // A `char` literal — but `'a` is a lifetime and stays.
        if c == '\'' {
            let escaped = chars.get(i + 1) == Some(&'\\');
            let plain = chars.get(i + 2) == Some(&'\'');
            if escaped || plain {
                out.push(' ');
                i += 1;
                let mut skip = false;
                while let Some(&inner) = chars.get(i) {
                    out.push(if inner == '\n' { '\n' } else { ' ' });
                    i += 1;
                    if skip {
                        skip = false;
                    } else if inner == '\\' {
                        skip = true;
                    } else if inner == '\'' {
                        break;
                    }
                }
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

// --------------------------------------------------------------------- versions ---

/// release-please's own config, which is also the list of files this check
/// reads. Restating that list here would be a second copy of one fact — the
/// exact shape this check exists to catch.
const RELEASE_PLEASE_CONFIG: &str = "release-please-config.json";
/// release-please's record of the current version.
const RELEASE_PLEASE_MANIFEST: &str = ".release-please-manifest.json";
/// The comment `src/updaters/generic.ts` looks for. It must be on the SAME
/// line as the version, and only the first semver-shaped substring on that
/// line is replaced.
const RELEASE_PLEASE_ANNOTATION: &str = "x-release-please-version";

/// Every version release-please owns agrees, and every line it must rewrite
/// still carries its annotation.
///
/// # Why this exists
///
/// `release.yml` derives the Docker tag straight from the git ref
/// (`docker/metadata-action`'s `type=semver`) and never compares it against
/// any manifest — so nothing anywhere checks that the tree's version and the
/// tag agree, before or after a release.
///
/// The regression this is actually built for is quieter than a mismatch.
/// `deny.toml`'s `[bans] wildcards = "deny"` forces every internal Cargo
/// dependency to carry `version = "X.Y.Z"` beside its `path`, and a bare
/// `"0.1.0"` is `^0.1.0`, which for a 0.x version does not cross a minor
/// boundary. There are FOURTEEN such pins — eleven in the root manifest and,
/// found only by running `cargo metadata` rather than by reading, three more
/// in member manifests. Miss one and the release pull request does not merely
/// look untidy, it fails to resolve:
///
/// ```text
/// error: failed to select a version for the requirement `vpay-core = "^0.1.0"`
/// candidate versions found which didn't match: 0.2.0
/// ```
///
/// Adding a fifteenth internal dependency is an ordinary thing to do, and
/// nothing about it suggests you have just armed that failure for the next
/// release. This check is what says so.
///
/// # Deliberately not checked
///
/// An annotated line in a file the config does not list — that needs a
/// whole-tree walk and requires writing an annotation while never touching
/// the config. Named rather than left to look like an oversight.
fn verify_versions(root: &Path) -> Result<(), String> {
    let config = fs::read_to_string(root.join(RELEASE_PLEASE_CONFIG))
        .map_err(|e| format!("{RELEASE_PLEASE_CONFIG}: {e}"))?;
    let (generic_paths, json_paths) = release_please_extra_files(&config)?;

    let mut found: Vec<(String, String)> = Vec::new();
    let mut problems: Vec<String> = Vec::new();

    let manifest = fs::read_to_string(root.join(RELEASE_PLEASE_MANIFEST))
        .map_err(|e| format!("{RELEASE_PLEASE_MANIFEST}: {e}"))?;
    match json_string_field(&manifest, ".") {
        Some(v) => found.push((format!("{RELEASE_PLEASE_MANIFEST} (\".\")"), v)),
        None => problems.push(format!("  {RELEASE_PLEASE_MANIFEST}: no \".\" entry")),
    }

    for rel in &json_paths {
        let text = fs::read_to_string(root.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
        match json_string_field(&text, "version") {
            Some(v) => found.push((format!("{rel} ($.version)"), v)),
            None => problems.push(format!("  {rel}: no \"version\" field")),
        }
    }

    for rel in &generic_paths {
        let text = fs::read_to_string(root.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
        let mut annotated = 0;
        for (n, line) in text.lines().enumerate() {
            if !line.contains(RELEASE_PLEASE_ANNOTATION) {
                continue;
            }
            annotated += 1;
            match first_semver(line) {
                Some(v) => found.push((format!("{rel}:{}", n + 1), v)),
                None => problems.push(format!(
                    "  {rel}:{}: carries {RELEASE_PLEASE_ANNOTATION} but no version to replace, so release-please rewrites nothing on it",
                    n + 1
                )),
            }
        }
        if annotated == 0 {
            problems.push(format!(
                "  {rel}: listed in {RELEASE_PLEASE_CONFIG}'s extra-files but carries no {RELEASE_PLEASE_ANNOTATION} line, so release-please will never change it"
            ));
        }
    }

    // The direction that catches the caret-range break: an internal Cargo
    // dependency pin with no annotation. Every `Cargo.toml` in the tree, not
    // only the ones already listed, because adding a pin to a NEW member
    // manifest is exactly how the three in `vpay-api`, `vpay-worker` and
    // `backends/tests/integration` came to be missed.
    for rel in cargo_manifests(root) {
        let text = match fs::read_to_string(root.join(&rel)) {
            Ok(t) => t,
            Err(_) => continue,
        };
        for (n, line) in text.lines().enumerate() {
            if is_internal_pin(line) && !line.contains(RELEASE_PLEASE_ANNOTATION) {
                problems.push(format!(
                    "  {rel}:{}: an internal `version = \"…\"` pin with no {RELEASE_PLEASE_ANNOTATION} comment. A bare \"X.Y.Z\" is `^X.Y.Z`, which for a 0.x version does not cross a minor boundary — leave this behind and the next release fails to resolve (`failed to select a version for the requirement …`), not merely looks stale. Annotate it and add its file to {RELEASE_PLEASE_CONFIG}'s extra-files",
                    n + 1
                ));
            }
        }
    }

    if problems.is_empty() {
        let mut versions: Vec<&str> = found.iter().map(|(_, v)| v.as_str()).collect();
        versions.sort_unstable();
        versions.dedup();
        if let [one] = versions.as_slice() {
            println!(
                "verify-versions: ok — {} version references all say {one}",
                found.len()
            );
            return Ok(());
        }
        for (place, v) in &found {
            problems.push(format!("  {place}: {v}"));
        }
    }

    Err(format!(
        "release version references disagree, or a release-please annotation is missing:\n{}\n\nEvery line above is one release-please owns. They must all hold the same version, and every file in {RELEASE_PLEASE_CONFIG}'s extra-files must keep at least one `{RELEASE_PLEASE_ANNOTATION}` comment for it to act on.",
        problems.join("\n")
    ))
}

/// The `extra-files` entries, split by updater type — and a hard refusal of
/// the bare-string form.
///
/// # Why a bare string is refused rather than accepted
///
/// It looks like the obvious spelling and it is a trap. release-please's
/// `base.ts` does NOT give a bare string the Generic (annotation-only)
/// updater; it infers an updater from the file extension:
///
/// ```text
/// .json        -> CompositeUpdater(GenericJson('$.version'),  Generic)
/// .yaml/.yml   -> CompositeUpdater(GenericYaml('$.version'),  Generic)
/// .toml        -> CompositeUpdater(GenericToml('$.version'),  Generic)
/// .xml         -> CompositeUpdater(GenericXml('/*/version'),  Generic)
/// anything else-> Generic
/// ```
///
/// `GenericYaml` reparses the document and re-serialises it. On the v0.1.1
/// release that turned `deploy/helm/vpay/Chart.yaml` from 48 lines into 13 —
/// every comment destroyed, including the one explaining that `version:` is
/// the chart's own hand-bumped lifecycle. It then set that `version:` (0.2.0
/// -> 0.1.1, a downgrade) because `$.version` is the top-level key, and left
/// `appVersion` — the field actually annotated — untouched, because the
/// annotation had just been serialised away. `pubspec.yaml` lost its comments
/// the same way.
///
/// `{"type": "generic", "path": …}` routes to `case 'generic'` and runs the
/// Generic updater alone. That is the only form this repository allows, so
/// the next `.yaml` file added here cannot repeat it.
fn release_please_extra_files(config: &str) -> Result<(Vec<String>, Vec<String>), String> {
    let mut generic = Vec::new();
    let mut json_paths = Vec::new();
    let mut pending_type: Option<String> = None;
    let mut inside = false;

    for line in config.lines() {
        if line.contains("\"extra-files\"") {
            inside = true;
            continue;
        }
        if !inside {
            continue;
        }
        if line.trim_start().starts_with(']') {
            break;
        }
        let trimmed = line.trim().trim_end_matches(',');

        // A whole object on one line: `{ "type": "generic", "path": "..." }`.
        // A parser that only understood the multi-line spelling would silently
        // skip the compact one and then report "no generic entries" instead of
        // checking them.
        if trimmed.contains("\"type\":") && trimmed.contains("\"path\":") {
            if let (Some(ty), Some(path)) = (
                value_after(trimmed, "\"type\":"),
                value_after(trimmed, "\"path\":"),
            ) {
                classify_extra_file(ty.as_str(), path, &mut generic, &mut json_paths)?;
            }
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("\"type\":") {
            pending_type = unquote(rest.trim());
        } else if let Some(rest) = trimmed.strip_prefix("\"path\":") {
            let Some(path) = unquote(rest.trim()) else {
                continue;
            };
            let Some(ty) = pending_type.take() else {
                return Err(format!(
                    "{RELEASE_PLEASE_CONFIG}: extra-files entry {path} has no \"type\". It must be declared explicitly — see this function's own doc comment"
                ));
            };
            classify_extra_file(ty.as_str(), path, &mut generic, &mut json_paths)?;
        } else if !trimmed.contains(':') && trimmed.matches('"').count() == 2 {
            let path = unquote(trimmed).unwrap_or_else(|| trimmed.to_owned());
            return Err(format!(
                "{RELEASE_PLEASE_CONFIG}: extra-files entry {path} is a BARE STRING. release-please picks an updater from the file extension for those, and a .yaml/.yml one gets GenericYaml('$.version'), which reparses and re-serialises the document — it destroyed this repo's Chart.yaml (48 lines -> 13, every comment gone) on the v0.1.1 release. Write it as {{\"type\": \"generic\", \"path\": \"{path}\"}} instead"
            ));
        }
    }

    if generic.is_empty() {
        return Err(format!(
            "{RELEASE_PLEASE_CONFIG}: found no `type: generic` extra-files entries. This parser is line-based; if the config was reformatted, reformat it back or teach the parser the new shape — do not leave the check passing vacuously"
        ));
    }
    if json_paths.is_empty() {
        return Err(format!(
            "{RELEASE_PLEASE_CONFIG}: found no `type: json` extra-files entry"
        ));
    }
    Ok((generic, json_paths))
}

/// Route one `extra-files` entry to its bucket, refusing a type this check has
/// not been taught — a skipped entry is an unchecked file.
fn classify_extra_file(
    ty: &str,
    path: String,
    generic: &mut Vec<String>,
    json_paths: &mut Vec<String>,
) -> Result<(), String> {
    match ty {
        "generic" => generic.push(path),
        "json" => json_paths.push(path),
        other => {
            return Err(format!(
                "{RELEASE_PLEASE_CONFIG}: extra-files entry {path} has type {other:?}. Only \"generic\" and \"json\" are used here; anything else either reparses the file or needs this check taught about it"
            ));
        }
    }
    Ok(())
}

/// The first quoted value following `key` on a line.
fn value_after(line: &str, key: &str) -> Option<String> {
    let idx = line.find(key)?;
    unquote(line.get(idx + key.len()..)?.trim_start())
}

/// `"text"` -> `text`, and anything else -> `None`.
fn unquote(s: &str) -> Option<String> {
    let inner = s.strip_prefix('"')?;
    let end = inner.find('"')?;
    if inner[..end].is_empty() {
        return None;
    }
    Some(inner[..end].to_owned())
}

/// The string value of a top-level `"<key>": "<value>"` pair.
fn json_string_field(text: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":");
    let after = text.lines().find_map(|l| l.trim().strip_prefix(&needle))?;
    unquote(after.trim_start())
}

/// The first `X.Y.Z` on a line — the substring release-please's generic
/// updater replaces, and only the first.
///
/// Written without indexing because this workspace denies
/// `clippy::indexing_slicing`. Splitting on "not a digit and not a dot"
/// yields tokens of digits and dots only, so `windows(3)` over their dot
/// segments finds the first genuine triple: it steps past the empty leading
/// segments of something like `..1.2.3`, and it stops at the first three of
/// `0.3.10+9.0.33` (the `+` is a token boundary) exactly as the regex does.
fn first_semver(line: &str) -> Option<String> {
    for token in line.split(|c: char| !c.is_ascii_digit() && c != '.') {
        let segments: Vec<&str> = token.split('.').collect();
        for window in segments.windows(3) {
            if let [major, minor, patch] = window
                && !major.is_empty()
                && !minor.is_empty()
                && !patch.is_empty()
            {
                return Some(format!("{major}.{minor}.{patch}"));
            }
        }
    }
    None
}

/// `name = { path = "...", version = "X.Y.Z" }` — an internal dependency
/// carrying the version pin `deny.toml`'s wildcard ban forces on it.
fn is_internal_pin(line: &str) -> bool {
    let t = line.trim_start();
    !t.starts_with('#') && t.contains("path = \"") && t.contains("version = \"") && t.contains('{')
}

/// Every tracked `Cargo.toml`, from `git ls-files` rather than a directory
/// walk.
///
/// A filesystem walk was the first attempt and it was wrong in a way only
/// running it showed: this repository has sibling checkouts of ITSELF under
/// `.claude/worktrees/`, so the walk found every other session's copy of
/// `Cargo.toml` and reported each of their fourteen pins as a finding. Ninety
/// false positives naming files that are not in this tree.
///
/// `git ls-files` is the definition this check actually wants — tracked, in
/// this working tree, ignoring `target/`, `node_modules/` and every nested
/// checkout for free — and it is the same command `release-please.yml` uses
/// to find the lockfiles it refreshes.
fn cargo_manifests(root: &Path) -> Vec<String> {
    let Ok(output) = std::process::Command::new("git")
        .args(["ls-files", "*Cargo.toml"])
        .current_dir(root)
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_owned)
        .collect()
}

/// `verify-versions`' parser, pinned.
///
/// [#201](https://github.com/vaam-apps/vpay/pull/201) added the gate and
/// [#204](https://github.com/vaam-apps/vpay/pull/204) gave it the bare-string
/// refusal after `v0.1.1` destroyed two files; neither landed a test, and #204
/// proved its rule by editing the real config by hand and putting it back. That
/// works once. This module is what makes the rules survive the next edit —
/// including the one rule whose whole value is that it refuses the shape the
/// repository itself was in two commits ago.
#[cfg(test)]
mod version_tests {
    use super::*;

    /// A config in the shape `json.dump(indent=2)` and prettier both produce,
    /// so these tests fail the way the real file would.
    fn config(entries: &str) -> String {
        format!("{{\n  \"extra-files\": [\n{entries}\n  ]\n}}\n")
    }

    const GENERIC_CHART: &str = "    {\n      \"type\": \"generic\",\n      \"path\": \"deploy/helm/vpay/Chart.yaml\"\n    }";
    const JSON_PKG: &str = "    {\n      \"type\": \"json\",\n      \"path\": \"sdks/nodejs/package.json\",\n      \"jsonpath\": \"$.version\"\n    }";

    /// The split the rest of `verify_versions` depends on: a `generic` entry is
    /// checked for an annotation, a `json` one is read for `$.version`. Putting
    /// a YAML file in the second list is what the parser did before #204, and
    /// it made the gate open `Chart.yaml` looking for a `"version"` field.
    #[test]
    fn a_generic_entry_and_a_json_entry_land_in_different_lists() {
        let (generic, json_paths) =
            release_please_extra_files(&config(&format!("{GENERIC_CHART},\n{JSON_PKG}")))
                .expect("one entry of each kind parses");
        assert_eq!(generic, ["deploy/helm/vpay/Chart.yaml"]);
        assert_eq!(json_paths, ["sdks/nodejs/package.json"]);
        // The `"jsonpath"` line must not be mistaken for a second `"path"`.
        assert_eq!(json_paths.len(), 1);
    }

    /// #204's second commit taught the parser the compact spelling. Nothing
    /// pinned it, and the failure it fixes is quiet: a skipped entry is a file
    /// release-please rewrites and this gate never looks at.
    #[test]
    fn the_single_line_object_spelling_is_parsed_too() {
        let (generic, json_paths) = release_please_extra_files(&config(
            "    { \"type\": \"generic\", \"path\": \"Cargo.toml\" },\n    { \"type\": \"json\", \"path\": \"sdks/nodejs/package.json\", \"jsonpath\": \"$.version\" }",
        ))
        .expect("the compact spelling parses");
        assert_eq!(generic, ["Cargo.toml"]);
        assert_eq!(json_paths, ["sdks/nodejs/package.json"]);
    }

    /// **The regression itself, as a test.** This is the config this repository
    /// carried until #204, and every gate here was green on it while the next
    /// release stood ready to destroy `Chart.yaml` again.
    #[test]
    fn a_bare_string_entry_is_refused_and_the_message_names_the_repair() {
        for path in [
            "deploy/helm/vpay/Chart.yaml",
            "sdks/flutter/vpay_checkout_flutter/pubspec.yaml",
            "Cargo.toml",
            "sdks/nodejs/src/version.ts",
        ] {
            let err = release_please_extra_files(&config(&format!(
                "    \"{path}\",\n{GENERIC_CHART},\n{JSON_PKG}"
            )))
            .expect_err("a bare string is not a pass");
            assert!(err.contains(path), "names the file: {err}");
            assert!(
                err.contains("\"type\": \"generic\""),
                "names the repair: {err}"
            );
        }
    }

    /// An updater this check has not been taught is an error naming the type,
    /// never a skip. `yaml`, `toml`, `xml` and `pom` are all real
    /// release-please types, and each of them reparses the file it names.
    #[test]
    fn an_unmodelled_type_is_refused_by_name() {
        for ty in ["yaml", "toml", "xml", "pom"] {
            let err = release_please_extra_files(&config(&format!(
                "    {{\n      \"type\": \"{ty}\",\n      \"path\": \"some/file\"\n    }},\n{GENERIC_CHART},\n{JSON_PKG}"
            )))
            .expect_err("an unmodelled type is not a pass");
            assert!(err.contains("some/file"), "names the file: {err}");
            assert!(err.contains(ty), "names the type: {err}");
        }
    }

    /// The multi-line branch consumes the `"type"` it saw last, so an object
    /// with a `"path"` and no `"type"` before it is refused rather than guessed
    /// at. release-please's own config schema requires the key.
    #[test]
    fn a_multi_line_object_with_no_type_is_refused() {
        let err = release_please_extra_files(&config(&format!(
            "    {{\n      \"path\": \"deploy/helm/vpay/Chart.yaml\"\n    }},\n{JSON_PKG}"
        )))
        .expect_err("an object with no type is not a pass");
        assert!(err.contains("no \"type\""), "says what is missing: {err}");
    }

    /// **A known hole, pinned rather than hidden.** The compact branch is
    /// entered only when the line carries BOTH keys, so a single-line object
    /// with a `"path"` and no `"type"` matches no branch at all and is skipped
    /// in silence — where the multi-line spelling of the same mistake is an
    /// error. It is caught today only by the emptiness tripwires below.
    ///
    /// It is left as it is on purpose: this parser is kept byte-identical to
    /// `vsms`' copy so the two cannot drift, and closing this needs the change
    /// made in both. `docs/status/gates.md` § 2026-09-18 names it.
    #[test]
    fn a_single_line_object_with_no_type_is_skipped_silently_and_that_is_a_known_hole() {
        let (generic, json_paths) = release_please_extra_files(&config(&format!(
            "    {{ \"path\": \"deploy/helm/vpay/Chart.yaml\" }},\n{GENERIC_CHART},\n{JSON_PKG}"
        )))
        .expect("today it parses — this assertion is the record of a gap, not an endorsement");
        assert_eq!(
            generic,
            ["deploy/helm/vpay/Chart.yaml"],
            "the typed entry, once — the untyped one contributed nothing"
        );
        assert_eq!(json_paths, ["sdks/nodejs/package.json"]);
    }

    /// Both emptiness tripwires. The parser reads one JSON key per line, so a
    /// reformat it cannot follow must fail loudly rather than find nothing and
    /// call the repository clean.
    #[test]
    fn a_config_this_parser_cannot_follow_is_an_error_in_both_directions() {
        let no_generic = release_please_extra_files(&config(JSON_PKG))
            .expect_err("no generic entry is a reformat, not a clean config");
        assert!(no_generic.contains("generic"), "{no_generic}");

        let no_json = release_please_extra_files(&config(GENERIC_CHART))
            .expect_err("no json entry is a reformat, not a clean config");
        assert!(no_json.contains("json"), "{no_json}");
    }

    /// `verify_versions` compares the first version-shaped substring of every
    /// annotated line, because `Generic`'s own `String.replace` is not global.
    /// What counts as "the first" is therefore the whole comparison.
    #[test]
    fn the_first_semver_on_a_line_is_what_release_please_would_replace() {
        assert_eq!(
            first_semver("appVersion: \"0.1.1\" # x-release-please-version"),
            Some("0.1.1".to_owned())
        );
        assert_eq!(
            first_semver("version: 0.1.1 # x-release-please-version"),
            Some("0.1.1".to_owned())
        );
        assert_eq!(
            first_semver(
                "vpay-core = { path = \"backends/crates/vpay-core\", version = \"0.1.1\" } # x-release-please-version"
            ),
            Some("0.1.1".to_owned())
        );
        assert_eq!(
            first_semver("version = \"0.1.1\" # x-release-please-version, was 0.2.0"),
            Some("0.1.1".to_owned()),
            "only the first"
        );
        assert_eq!(first_semver("publish_to: none"), None, "no digits at all");
        assert_eq!(
            first_semver("version: \"0.1\""),
            None,
            "two segments is not"
        );
        // A range is not a version, but it is three segments, so it reads as
        // one. Harmless today — `kubeVersion:` carries no annotation, so this
        // function is never handed it — but a line that grew both a range and
        // an annotation would compare the wrong number.
        assert_eq!(
            first_semver("kubeVersion: \">=1.27.0-0\""),
            Some("1.27.0".to_owned())
        );
    }

    /// `value_after` is what the compact branch reads both keys with. An
    /// unterminated or empty value must be `None` rather than a path made of
    /// whatever followed.
    #[test]
    fn value_after_reads_the_quoted_value_and_nothing_else() {
        let line = "{ \"type\": \"generic\", \"path\": \"a/b.yaml\" }";
        assert_eq!(value_after(line, "\"type\":"), Some("generic".to_owned()));
        assert_eq!(value_after(line, "\"path\":"), Some("a/b.yaml".to_owned()));
        assert_eq!(value_after(line, "\"jsonpath\":"), None, "absent key");
        assert_eq!(
            value_after("{ \"path\": \"\" }", "\"path\":"),
            None,
            "empty"
        );
    }
}

#[cfg(test)]
mod doc_report_tests {
    use super::*;

    /// The two numbers ADR-0016 standard 6 asks the report to publish, and the
    /// line that separates them from the doc counts: a `//` comment is neither
    /// documentation nor code.
    #[test]
    fn an_in_file_comment_is_counted_as_neither_doc_nor_code() {
        let counts = count_doc_and_code(
            "/// documentation\n//! module documentation\n// an in-file comment\nlet x = 1;\n\n",
        );
        assert_eq!(counts.doc, 2);
        assert_eq!(counts.comment, 1);
        assert_eq!(counts.code, 1);
        // The design's own denominator is unchanged by the split: every
        // non-doc line still counts, blanks and comments included.
        assert_eq!(counts.other, 3);
    }

    /// `verify-docs` is a report and this is what "advisory" has to mean in
    /// practice: no number it prints can be wrong in a way that fails a build,
    /// because it returns nothing to fail on.
    #[test]
    fn the_comment_count_is_a_report_and_returns_nothing_to_fail_on() {
        let counts = count_doc_and_code("// only comments\n// and more\n");
        assert_eq!(counts.comment, 2);
        assert_eq!(counts.code, 0);
        assert_eq!(
            ratio_tenths(counts.comment, counts.code),
            0,
            "no divide by zero"
        );
    }

    #[test]
    fn an_externalised_module_doc_is_counted_in_both_spellings() {
        assert_eq!(
            included_doc_sites(
                "#![doc = include_str!(\"../README.md\")]\n#[doc = include_str!(\"x.md\")]\nfn f() {}\n"
            ),
            2
        );
    }

    /// Prose about the attribute is not the attribute. The report counts a
    /// habit, and a document describing the habit is not evidence of it.
    #[test]
    fn a_doc_comment_mentioning_include_str_is_not_a_module_doc() {
        assert_eq!(
            included_doc_sites("/// Use `doc = include_str!(\"x.md\")` for long module docs.\n"),
            0
        );
    }

    /// Everything this report prints is a `path:line`, and every line number
    /// comes from counting characters in [`strip_code_noise`]'s output
    /// against the source. If that function ever removed a character instead
    /// of blanking it, every number after the removal would be wrong and
    /// nothing else here would notice.
    #[test]
    fn blanking_noise_changes_no_character_count_and_no_line_count() {
        let source = r####"
//! A header /* with a block comment */ and a "quoted" thing.
/// ```ignore
fn f() -> &'static str {
    let sql = r#"SELECT '{' FROM "t" -- not a comment"#;
    let brace = '{';
    let escaped = '\'';
    "a \" string with // and /* inside"
}
"####;
        let cleaned = strip_code_noise(source);
        assert_eq!(
            cleaned.chars().count(),
            source.chars().count(),
            "a blanked character must still be one character"
        );
        assert_eq!(cleaned.lines().count(), source.lines().count());
        assert!(
            !cleaned.contains("SELECT"),
            "a raw string's body must not survive: {cleaned}"
        );
        assert!(!cleaned.contains("not a comment"));
        assert!(cleaned.contains("fn f"), "code itself must survive");
    }

    #[test]
    fn the_production_region_stops_at_the_first_cfg_test() {
        let region = production_region(
            "fn shipped() {}\n#[cfg(test)]\nmod tests {\n    fn only_in_tests() {}\n}\n",
        );
        assert!(region.raw.contains("fn shipped"));
        assert!(!region.raw.contains("only_in_tests"));
    }

    /// The defect this report shipped with for one run: three files in
    /// `vpay-worker` and `vpay-worker-bin` *discuss* `#[cfg(test)]` in their
    /// module headers, and a scan over raw text stopped at the sentence —
    /// silently dropping two 200-line functions and two `#[expect]`s.
    #[test]
    fn a_cfg_test_written_in_a_comment_or_a_string_does_not_end_the_region() {
        let region = production_region(concat!(
            "//! This module has no `#[cfg(test)]` variant, deliberately.\n",
            "const NOTE: &str = \"#[cfg(test)]\";\n",
            "fn shipped() {}\n",
            "#[cfg(test)]\nmod tests {}\n",
        ));
        assert!(
            region.raw.contains("fn shipped"),
            "the region ended early: {}",
            region.raw
        );
        assert!(!region.raw.contains("mod tests"));
    }

    #[test]
    fn the_production_only_spelling_does_not_end_the_region() {
        let region = production_region("#[cfg(not(test))]\nfn shipped() {}\n");
        assert!(region.raw.contains("fn shipped"));
    }

    #[test]
    fn doc_lines_code_lines_and_everything_else_are_counted_apart() {
        let counts = count_doc_and_code(concat!(
            "//! module doc\n",
            "\n",
            "/// item doc\n",
            "// an ordinary comment\n",
            "/* a block\n",
            "   comment */\n",
            "pub fn f() {}\n",
        ));
        assert_eq!(counts.doc, 2, "`//!` and `///`, and nothing else");
        assert_eq!(counts.code, 1, "only `pub fn f() {{}}`");
        assert_eq!(
            counts.other, 5,
            "the design's denominator: every non-doc line, blanks and comments included"
        );
        assert_eq!(counts.example, 0);
        assert_eq!(counts.prose(), 2);
    }

    /// Step 7 turns prose into compiled examples, and a report that counted
    /// them as comment volume would score doing exactly what the step asked
    /// for as a regression: `vpay-core`'s prose fell 1019 -> 803 while its
    /// total doc lines rose 1043 -> 1412.
    #[test]
    fn a_fenced_example_is_counted_apart_from_prose() {
        let counts = count_doc_and_code(concat!(
            "/// One line of prose.\n",
            "///\n",
            "/// ```\n",
            "/// let x = 1;\n",
            "/// assert_eq!(x, 1);\n",
            "/// ```\n",
            "/// A closing line of prose.\n",
            "pub fn f() {}\n",
        ));
        assert_eq!(counts.doc, 7, "every doc line still counts once");
        assert_eq!(
            counts.example, 4,
            "the two fence delimiters and the two lines between them"
        );
        assert_eq!(counts.prose(), 3);
        assert_eq!(counts.code, 1);
    }

    #[test]
    fn a_fence_does_not_bleed_past_the_item_it_is_written_in() {
        let counts = count_doc_and_code(concat!(
            "/// ```\n",
            "/// let x = 1;\n",
            "pub fn unterminated() {}\n",
            "\n",
            "/// Prose belonging to the next item.\n",
            "pub fn g() {}\n",
        ));
        assert_eq!(
            counts.example, 2,
            "the unclosed fence ends with its own doc block"
        );
        assert_eq!(counts.prose(), 1);
    }

    #[test]
    fn a_fence_with_an_info_string_is_still_a_fence() {
        let counts = count_doc_and_code(concat!(
            "//! ```rust,no_run\n",
            "//! let x = 1;\n",
            "//! ```\n",
            "//! Prose.\n",
        ));
        assert_eq!(counts.example, 3);
        assert_eq!(counts.prose(), 1);
    }

    #[test]
    fn a_brace_inside_a_string_does_not_swallow_the_rest_of_the_file() {
        let mut source = String::from("fn short() {\n    let _ = \"{ { {\";\n}\n");
        source.push_str("fn long() {\n");
        for i in 0..90 {
            source.push_str(&format!("    let _x{i} = \"}}\";\n"));
        }
        source.push_str("}\n");
        let found = long_functions(&production_region(&source).cleaned);
        assert_eq!(found.len(), 1, "only the long one: {found:?}");
        let Some(func) = found.first() else {
            panic!("no function found")
        };
        assert_eq!(func.name, "long");
        assert_eq!(func.line, 4, "the `fn` line, not the first attribute");
        assert_eq!(func.length, 92, "signature through closing brace inclusive");
    }

    #[test]
    fn a_declaration_with_no_body_is_not_a_function_of_any_length() {
        let mut source = String::from("trait T {\n    fn declared(&self) -> u8;\n");
        // A body long enough to be reported, so that mis-attributing the
        // declaration to it would be visible.
        source.push_str("    fn implemented(&self) -> u8 {\n");
        for _ in 0..85 {
            source.push_str("        let _ = 1;\n");
        }
        source.push_str("        1\n    }\n}\n");
        let found = long_functions(&production_region(&source).cleaned);
        assert_eq!(found.len(), 1);
        assert!(found.iter().all(|f| f.name == "implemented"));
    }

    #[test]
    fn a_semicolon_inside_a_signature_does_not_hide_the_body() {
        let mut source = String::from("fn f(buf: [u8; 4]) -> [u8; 4] {\n");
        for _ in 0..85 {
            source.push_str("    let _ = 1;\n");
        }
        source.push_str("    buf\n}\n");
        let found = long_functions(&production_region(&source).cleaned);
        assert_eq!(found.len(), 1, "the `; 4]` is not the end of a declaration");
    }

    #[test]
    fn a_function_one_line_short_of_the_threshold_is_not_reported() {
        // Signature line + body + closing brace, so a function of exactly
        // `n` lines has `n - 2` body lines.
        let of_length = |n: usize| {
            let body = "    let _ = 1;\n".repeat(n - 2);
            let source = format!("fn f() {{\n{body}}}\n");
            let found = long_functions(&production_region(&source).cleaned);
            assert!(
                found.iter().all(|f| f.length == n),
                "a {n}-line function measured as {found:?}"
            );
            found.len()
        };
        assert_eq!(
            of_length(LONG_FUNCTION_LINES - 1),
            0,
            "{LONG_FUNCTION_LINES} is the floor"
        );
        assert_eq!(of_length(LONG_FUNCTION_LINES), 1);
    }

    #[test]
    fn only_an_ignore_fence_in_a_doc_comment_counts() {
        let lines = ignore_fences(concat!(
            "/// ```ignore\n",
            "/// ```rust,ignore\n",
            "//! ```text\n",
            "/// ```no_run\n",
            "/// ```\n",
            "// ```ignore\n",
        ));
        assert_eq!(
            lines,
            vec![1, 2],
            "`text`, `no_run`, a bare fence and an ordinary comment are not it"
        );
    }

    #[test]
    fn an_allow_is_counted_where_it_is_written_and_nowhere_it_is_quoted() {
        let region = production_region(concat!(
            "/// Prefer this to `#[allow(dead_code)]`.\n",
            "const HINT: &str = \"#[expect(clippy::all)]\";\n",
            "#[allow(deprecated)]\n",
            "fn f() {}\n",
            "#![expect(clippy::print_stdout)]\n",
        ));
        let sites = allow_sites(&region);
        assert_eq!(
            sites.len(),
            2,
            "the doc comment and the string literal are not attributes: {sites:?}"
        );
        assert_eq!(
            sites.first().map(|(line, _)| *line),
            Some(3),
            "reported at the line it is written on"
        );
        assert!(
            sites
                .first()
                .is_some_and(|(_, text)| text == "#[allow(deprecated)]"),
            "reported as written: {sites:?}"
        );
        assert_eq!(sites.get(1).map(|(line, _)| *line), Some(5));
    }

    /// A lint silenced through `cfg_attr` is silenced, and is listed.
    ///
    /// Decisive: reverting `allow_sites` to the four bare needles fails the
    /// first assertion with `sites.len() == 0`. That was the shipping
    /// behaviour until 2026-09-11 and it is what let `vpay-db`'s
    /// `mod search_payment_intents` carry a `dead_code` allow that the
    /// `#[allow]` report did not mention.
    ///
    /// The second half is the other direction: a `cfg_attr` that silences
    /// nothing must not be counted, or the report becomes a list of
    /// conditional attributes rather than a list of silenced lints.
    #[test]
    fn a_lint_silenced_through_cfg_attr_is_counted_and_other_cfg_attrs_are_not() {
        let region = production_region(concat!(
            "#[cfg_attr(\n",
            "    not(test),\n",
            "    allow(\n",
            "        dead_code,\n",
            "        reason = \"no transport serves it yet\"\n",
            "    )\n",
            ")]\n",
            "mod m;\n",
            "#[cfg_attr(feature = \"serde\", derive(Serialize))]\n",
            "struct S;\n",
            "#[cfg_attr(unix, expect(unused_mut))]\n",
            "fn f() {}\n",
        ));
        let sites = allow_sites(&region);
        assert_eq!(
            sites.iter().map(|(line, _)| *line).collect::<Vec<_>>(),
            vec![1, 11],
            "the allow and the expect, and not the derive: {sites:?}"
        );
        assert!(
            sites
                .first()
                .is_some_and(|(_, text)| text.contains("allow(")),
            "reported whole enough to name the lint: {sites:?}"
        );
    }

    /// Every `#[expect]` in `vpay-worker` carries a `reason =` long enough
    /// that rustfmt breaks the attribute over four lines, and the first of
    /// them is the one part that names neither the lint nor the reason.
    #[test]
    fn an_attribute_rustfmt_wrapped_is_reported_whole() {
        let region = production_region(concat!(
            "#[expect(\n",
            "    clippy::too_many_arguments,\n",
            "    reason = \"every argument is a distinct fact\"\n",
            ")]\n",
            "fn f() {}\n",
        ));
        let sites = allow_sites(&region);
        assert_eq!(sites.len(), 1, "one attribute, not one per line: {sites:?}");
        assert_eq!(
            sites.first().map(|(_, text)| text.as_str()),
            Some(
                "#[expect( clippy::too_many_arguments, \
                 reason = \"every argument is a distinct fact\" )]"
            )
        );
    }

    /// [ADR-0007](../../docs/adr/0007-lint-policy.md) denies float arithmetic
    /// workspace-wide, so the ratio is integer division. A crate with no code
    /// lines must not divide by zero.
    #[test]
    fn the_ratio_is_integer_arithmetic_and_survives_an_empty_crate() {
        assert_eq!(percent(ratio_tenths(3413, 2370)), "144.0%");
        assert_eq!(percent(ratio_tenths(10, 86)), "11.6%");
        assert_eq!(percent(ratio_tenths(0, 0)), "0.0%");
        assert_eq!(percent(ratio_tenths(7, 0)), "0.0%");
    }
}

// ---------------------------------------------------------------------------
// gen-signing-key
// ---------------------------------------------------------------------------

/// The file name written under `--out`. Fixed rather than a flag: this is
/// the name the Kubernetes Secret key and the `--oauth-signing-key-file`
/// path in every deployment manifest are expected to agree on, and one
/// spelling in one place is what keeps them agreeing.
const SIGNING_KEY_FILE: &str = "oauth-signing-key.pem";

/// Modulus size of a generated key.
///
/// 3072, not the 2048 `vpay_api::op::keys` accepts as its floor. The floor is
/// what vpay refuses to go below for a key it is *handed*; this is what vpay
/// generates when the choice is its own, and there is no reason to generate
/// at the minimum. 3072 is NIST SP 800-57's 128-bit-security RSA size, still
/// universally supported by JWT verifiers, and the extra signing cost is
/// irrelevant at token-issuance rates.
const GENERATED_KEY_BITS: usize = 3072;

/// A freshly generated signing key: where it was written, and the public
/// half an operator has to be able to see.
/// `Debug` is safe to derive: every field is public information — a path, a
/// thumbprint and a public key. The private key is deliberately not a field
/// here at all, so it cannot reach a log through this type even by accident.
#[derive(Debug)]
struct GeneratedSigningKey {
    path: PathBuf,
    kid: String,
    public_jwk: String,
}

/// `cargo xtask gen-signing-key --out <dir>` — writes a new RS256 signing
/// key and prints its `kid` and public JWK.
///
/// The private key never leaves the file: nothing here writes it to stdout,
/// to a log, or to the database. `docs/flows/dashboard-auth.md` describes the
/// intended handling — the file's contents become a Kubernetes Secret, the
/// pod mounts it, and `--oauth-signing-key-file` points at the mount.
fn gen_signing_key(args: &[String]) -> Result<(), String> {
    let out =
        flag_value(args, "--out").ok_or_else(|| "gen-signing-key needs --out <dir>".to_string())?;

    let generated = generate_signing_key(Path::new(&out))?;

    println!("wrote {}", generated.path.display());
    println!("  {GENERATED_KEY_BITS}-bit RSA, PKCS#8 PEM, mode 0600");
    println!("kid: {}", generated.kid);
    println!("public JWK:");
    println!("{}", generated.public_jwk);
    println!();
    println!(
        "The private key is in that file and nowhere else. Put it in a Secret, mount it, and \
         point --oauth-signing-key-file / VPAY_OAUTH_SIGNING_KEY_FILE at the mount. vpay derives \
         the kid above from the key itself (RFC 7638), so it needs no separate configuration and \
         every replica computes the same one."
    );

    Ok(())
}

/// The half of [`gen_signing_key`] with no printing in it, so a test can
/// assert on the result rather than on stdout.
///
/// Refuses to overwrite: the file is created with `create_new`, which fails
/// if anything is already there. That is a single atomic syscall rather than
/// an "exists?" check followed by a write — the check-then-write version has
/// a window in which a second invocation can clobber the first one's key,
/// and a clobbered signing key is unrecoverable (every token it signed stops
/// verifying, and the PEM is not stored anywhere else by design).
fn generate_signing_key(out_dir: &Path) -> Result<GeneratedSigningKey, String> {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use rsa::pkcs8::{EncodePrivateKey as _, LineEnding};
    use rsa::traits::PublicKeyParts as _;

    fs::create_dir_all(out_dir).map_err(|e| format!("cannot create {}: {e}", out_dir.display()))?;
    let path = out_dir.join(SIGNING_KEY_FILE);

    let mut rng = rand::rngs::OsRng;
    let key = rsa::RsaPrivateKey::new(&mut rng, GENERATED_KEY_BITS)
        .map_err(|e| format!("RSA key generation failed: {e}"))?;
    let pem = key
        .to_pkcs8_pem(LineEnding::LF)
        .map_err(|e| format!("PKCS#8 encoding failed: {e}"))?;

    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        // Set at creation, not with a later `set_permissions`: between the
        // two there would be a moment in which a private key is readable by
        // everyone with access to the directory.
        options.mode(0o600);
    }
    let mut file = options.open(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            format!(
                "{} already exists; refusing to overwrite a signing key (every token it signed \
                 would stop verifying). Move it aside first if you really mean to replace it.",
                path.display()
            )
        } else {
            format!("cannot write {}: {e}", path.display())
        }
    })?;
    io::Write::write_all(&mut file, pem.as_bytes())
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;

    #[cfg(not(unix))]
    println!(
        "warning: file modes are only set on unix; check the permissions on {} yourself",
        path.display()
    );

    let n = URL_SAFE_NO_PAD.encode(key.n().to_bytes_be());
    let e = URL_SAFE_NO_PAD.encode(key.e().to_bytes_be());
    let kid = rfc7638_thumbprint(&n, &e);

    Ok(GeneratedSigningKey {
        public_jwk: format!(
            r#"{{"kty":"RSA","n":"{n}","e":"{e}","alg":"RS256","use":"sig","kid":"{kid}"}}"#
        ),
        kid,
        path,
    })
}

// ---------------------------------------------------------------------------
// gen-envelope-key
// ---------------------------------------------------------------------------

/// `cargo xtask gen-envelope-key --out <dir> --name <stem> [--world-readable]`
/// — writes `<stem>.seed` (32 random bytes, unpadded base64url, one line) and
/// `<stem>.pub` (the matching Ed25519 public key in the same encoding) under
/// `<dir>`, and prints the public half.
///
/// The seed is what `--envelope-signing-key-file` /
/// `VPAY_ENVELOPE_SIGNING_KEY_FILE` (the server's response keys) and
/// `vpay_sdk::Credentials::ed25519_seed_base64url` (a merchant's signing key)
/// read; the public half is what a merchant's `cose_keys` entry holds and what
/// a client pins as a server key. `.e2e/` and the chart's `ci/` values use
/// this for throwaway keys; a real deployment generates its own the same way
/// and keeps the seed in a Secret.
///
/// `--world-readable` writes mode 0644 instead of 0600, for exactly one case:
/// the compose e2e stack bind-mounts the files into a `FROM scratch` container
/// running as UID 65532. Never use it for a key that matters.
fn gen_envelope_key(args: &[String]) -> Result<(), String> {
    let out = flag_value(args, "--out")
        .ok_or_else(|| "gen-envelope-key needs --out <dir>".to_string())?;
    let name = flag_value(args, "--name")
        .ok_or_else(|| "gen-envelope-key needs --name <stem>".to_string())?;
    let world_readable = args.iter().any(|arg| arg == "--world-readable");

    let public = generate_envelope_key(Path::new(&out), &name, world_readable)?;
    println!("wrote {out}/{name}.seed (Ed25519 seed, unpadded base64url) and {out}/{name}.pub");
    println!("public key: {public}");
    Ok(())
}

/// The half of [`gen_envelope_key`] with no printing in it. Refuses to
/// overwrite either file, for [`generate_signing_key`]'s reason: a clobbered
/// signing key is unrecoverable, and the check-then-write version has a window.
fn generate_envelope_key(
    out_dir: &Path,
    name: &str,
    world_readable: bool,
) -> Result<String, String> {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

    if name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.') {
        return Err(format!("--name {name:?} must be a plain file stem"));
    }
    fs::create_dir_all(out_dir).map_err(|e| format!("cannot create {}: {e}", out_dir.display()))?;

    let seed: [u8; 32] = rand::random();
    let signer = cratestack_cose::Ed25519Signer::from_seed(&seed);
    let public = signer
        .verify_key()
        .ed25519_bytes()
        .map(|bytes| URL_SAFE_NO_PAD.encode(bytes))
        .ok_or_else(|| "an Ed25519 signer has an Ed25519 public key".to_string())?;

    let write_new = |path: PathBuf, contents: &str, mode: u32| -> Result<(), String> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(mode);
        }
        #[cfg(not(unix))]
        let _ = mode;
        let mut file = options.open(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                format!(
                    "{} already exists; refusing to overwrite a key. Move it aside first if you \
                     really mean to replace it.",
                    path.display()
                )
            } else {
                format!("cannot write {}: {e}", path.display())
            }
        })?;
        io::Write::write_all(&mut file, contents.as_bytes())
            .map_err(|e| format!("cannot write {}: {e}", path.display()))
    };

    // The public half first: if it already exists, no seed has been written
    // that this run would then be unable to pair with it.
    write_new(
        out_dir.join(format!("{name}.pub")),
        &format!("{public}\n"),
        0o644,
    )?;
    write_new(
        out_dir.join(format!("{name}.seed")),
        &format!("{}\n", URL_SAFE_NO_PAD.encode(seed)),
        if world_readable { 0o644 } else { 0o600 },
    )?;
    Ok(public)
}

/// The RFC 7638 §3 JWK thumbprint of an RSA public key: SHA-256 over
/// `{"e":..,"kty":"RSA","n":..}` — those three members only, no whitespace,
/// lexicographic order — base64url encoded without padding.
///
/// **This is a second implementation of
/// `vpay_api::op::keys::rfc7638_thumbprint`, deliberately.** xtask has no
/// dependency on any workspace crate and gains nothing from acquiring one:
/// `verify-errors`/`verify-status`/`verify-no-mocks` are CI gates that run on
/// every change, and making them link `vpay-api` would mean compiling axum,
/// sqlx and the whole authkestra stack before the workspace can check its own
/// conventions. The cost of the duplication is the risk that the two drift,
/// so both are pinned to RFC 7638's own worked example by a test with the
/// same name in both crates: a drift in either one fails there, not silently
/// at the first token a merchant cannot verify.
fn rfc7638_thumbprint(n: &str, e: &str) -> String {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use sha2::Digest as _;

    let canonical = format!(r#"{{"e":"{e}","kty":"RSA","n":"{n}"}}"#);
    URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(canonical.as_bytes()))
}

/// Reads `--flag value` out of an argument list. Deliberately tiny: xtask
/// takes no dependency on an argument parser, and one flag on one command
/// does not justify the first.
fn flag_value(args: &[String], flag: &str) -> Option<String> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == flag {
            return iter.next().cloned();
        }
        if let Some(inline) = arg.strip_prefix(&format!("{flag}=")) {
            return Some(inline.to_string());
        }
    }
    None
}

#[cfg(test)]
mod signing_key_tests {
    use super::*;

    /// A directory under the system temp dir, unique per test, removed on
    /// drop. xtask has no `tempfile` dependency and one small guard is
    /// cheaper than acquiring one.
    ///
    /// `pub(crate)` because `sdk_parity_tests` builds a synthetic SDK tree
    /// with it: two test modules needing a temp directory is not a reason to
    /// have two temp-directory guards.
    pub(crate) struct TempDir(PathBuf);

    impl TempDir {
        pub(crate) fn new(label: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock is after the unix epoch")
                .as_nanos();
            let path = std::env::temp_dir()
                .join(format!("vpay-xtask-{label}-{}-{nanos}", std::process::id()));
            fs::create_dir_all(&path).expect("temp dir is creatable");
            Self(path)
        }

        /// The directory itself, for a caller that builds a tree inside it.
        pub(crate) fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The cross-crate drift guard described on [`rfc7638_thumbprint`]: the
    /// identical test, with the identical vector from RFC 7638 §3.1, exists
    /// in `vpay-api`'s `op::keys`. If these two implementations ever
    /// disagree, at least one of them fails here.
    #[test]
    fn the_thumbprint_matches_rfc_7638s_own_worked_example() {
        let n = "0vx7agoebGcQSuuPiLJXZptN9nndrQmbXEps2aiAFbWhM78LhWx4\
                 cbbfAAtVT86zwu1RK7aPFFxuhDR1L6tSoc_BJECPebWKRXjBZCiF\
                 V4n3oknjhMstn64tZ_2W-5JsGY4Hc5n9yBXArwl93lqt7_RN5w6C\
                 f0h4QyQ5v-65YGjQR0_FDW2QvzqY368QQMicAtaSqzs8KJZgnYb9\
                 c7d0zgdAZHzu6qMQvRL5hajrn1n91CbOpbISD08qNLyrdkt-bFTW\
                 hAI4vMQFh6WeZu0fM4lFd2NcRwr3XPksINHaQ-G_xBniIqbw0Ls1\
                 jF44-csFCur-kEgU8awapJzKnqDKgw"
            .replace([' ', '\n'], "");

        assert_eq!(
            rfc7638_thumbprint(&n, "AQAB"),
            "NzbLsXh8uDCcd-6MNwXF4W_7noWXFZAfHkxZsRGC9Xs"
        );
    }

    /// The round trip that matters: what is written to disk must parse back
    /// as the same key, and re-deriving the thumbprint from the *file*
    /// (rather than from the in-memory key) must give the `kid` that was
    /// printed — otherwise an operator would deploy a Secret under a `kid`
    /// vpay will never compute for it.
    #[test]
    fn a_generated_key_parses_back_off_disk_with_the_same_kid() {
        use base64::Engine as _;
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        use rsa::pkcs8::DecodePrivateKey as _;
        use rsa::traits::PublicKeyParts as _;

        let dir = TempDir::new("roundtrip");
        let generated = generate_signing_key(&dir.0).expect("key generation succeeds");

        let pem = fs::read_to_string(&generated.path).expect("the key file is readable");
        assert!(pem.starts_with("-----BEGIN PRIVATE KEY-----"), "PKCS#8 PEM");

        let reparsed = rsa::RsaPrivateKey::from_pkcs8_pem(&pem).expect("the file is a PKCS#8 key");
        assert_eq!(
            reparsed.n().bits(),
            GENERATED_KEY_BITS,
            "the generated key must be the advertised size"
        );

        let kid = rfc7638_thumbprint(
            &URL_SAFE_NO_PAD.encode(reparsed.n().to_bytes_be()),
            &URL_SAFE_NO_PAD.encode(reparsed.e().to_bytes_be()),
        );
        assert_eq!(
            kid, generated.kid,
            "the kid printed for an operator must be the kid the key itself yields"
        );
        assert!(
            generated.public_jwk.contains(&format!(r#""kid":"{kid}""#)),
            "the printed JWK carries the same kid: {}",
            generated.public_jwk
        );
        for private_member in [r#""d":"#, r#""p":"#, r#""q":"#, r#""dp":"#, r#""dq":"#] {
            assert!(
                !generated.public_jwk.contains(private_member),
                "the printed JWK must carry no private member ({private_member}): {}",
                generated.public_jwk
            );
        }
    }

    /// A signing key is unrecoverable once overwritten, so a second run must
    /// fail rather than clobber — and must leave the original file exactly
    /// as it was.
    #[test]
    fn it_refuses_to_overwrite_an_existing_key_file() {
        let dir = TempDir::new("no-clobber");
        let first = generate_signing_key(&dir.0).expect("the first generation succeeds");
        let original = fs::read_to_string(&first.path).expect("the key file is readable");

        let error = generate_signing_key(&dir.0).expect_err("a second generation must refuse");
        assert!(error.contains("refusing to overwrite"), "{error}");

        assert_eq!(
            fs::read_to_string(&first.path).expect("the key file is still readable"),
            original,
            "the existing key must be untouched by a refused generation"
        );
    }

    /// A private key must not be world- or group-readable. Unix-only because
    /// that is the only place a mode means anything; `generate_signing_key`
    /// prints a warning instead on other platforms.
    #[cfg(unix)]
    #[test]
    fn the_key_file_is_only_readable_by_its_owner() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = TempDir::new("mode");
        let generated = generate_signing_key(&dir.0).expect("key generation succeeds");

        let mode = fs::metadata(&generated.path)
            .expect("the key file exists")
            .permissions()
            .mode();
        assert_eq!(
            mode & 0o777,
            0o600,
            "expected mode 0600, found {:o}",
            mode & 0o777
        );
    }

    /// The envelope key round trip: the seed on disk is the 32 bytes the
    /// server and the SDK read, and the `.pub` beside it is the Ed25519 public
    /// key *they* derive from it — so a `cose_keys` entry copied from the file
    /// is the key the matching seed signs with.
    #[test]
    fn an_envelope_key_pair_on_disk_is_one_ed25519_key() {
        use base64::Engine as _;
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;

        let dir = TempDir::new("envelope");
        let printed = generate_envelope_key(&dir.0, "merchant", false).expect("generates");

        let seed_text = fs::read_to_string(dir.0.join("merchant.seed")).expect("seed file");
        let seed: [u8; 32] = URL_SAFE_NO_PAD
            .decode(seed_text.trim())
            .expect("unpadded base64url")
            .try_into()
            .expect("32 bytes");
        let derived = cratestack_cose::Ed25519Signer::from_seed(&seed)
            .verify_key()
            .ed25519_bytes()
            .expect("an Ed25519 key");
        assert_eq!(URL_SAFE_NO_PAD.encode(derived), printed);
        assert_eq!(
            fs::read_to_string(dir.0.join("merchant.pub"))
                .expect("pub file")
                .trim(),
            printed
        );
        assert_eq!(seed_text.matches('\n').count(), 1, "one line, one newline");
    }

    #[test]
    fn an_envelope_key_is_never_overwritten_and_its_name_is_a_stem() {
        let dir = TempDir::new("envelope-no-clobber");
        generate_envelope_key(&dir.0, "k", false).expect("first");
        let seed = fs::read_to_string(dir.0.join("k.seed")).expect("seed");

        let error = generate_envelope_key(&dir.0, "k", false).expect_err("second refuses");
        assert!(error.contains("refusing to overwrite"), "{error}");
        assert_eq!(
            fs::read_to_string(dir.0.join("k.seed")).expect("seed"),
            seed
        );

        for bad in ["", "../x", "a/b", ".hidden"] {
            assert!(
                generate_envelope_key(&dir.0, bad, false).is_err(),
                "{bad:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_envelope_seed_is_private_unless_the_e2e_stack_asks_otherwise() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = TempDir::new("envelope-mode");
        generate_envelope_key(&dir.0, "private", false).expect("generates");
        generate_envelope_key(&dir.0, "shared", true).expect("generates");
        let mode = |name: &str| {
            fs::metadata(dir.0.join(name))
                .expect("exists")
                .permissions()
                .mode()
                & 0o777
        };
        assert_eq!(mode("private.seed"), 0o600);
        assert_eq!(mode("shared.seed"), 0o644);
        assert_eq!(mode("private.pub"), 0o644);
    }

    #[test]
    fn the_out_flag_is_read_in_both_spellings_and_required() {
        let spaced = [
            "gen-signing-key".to_string(),
            "--out".to_string(),
            "/tmp/x".to_string(),
        ];
        assert_eq!(flag_value(&spaced, "--out"), Some("/tmp/x".to_string()));

        let inline = ["gen-signing-key".to_string(), "--out=/tmp/y".to_string()];
        assert_eq!(flag_value(&inline, "--out"), Some("/tmp/y".to_string()));

        let missing = ["gen-signing-key".to_string()];
        assert_eq!(flag_value(&missing, "--out"), None);
        assert!(gen_signing_key(&missing).is_err(), "--out is required");
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::signing_key_tests::TempDir;

    #[test]
    fn dev_dependencies_are_excluded_from_the_runtime_section() {
        let manifest = "\
[dependencies]
axum = \"0.8\"

[dev-dependencies]
vpay-testkit = { path = \"x\" }
";
        let runtime = runtime_dependency_section(manifest);
        assert!(runtime.contains("axum"));
        assert!(!runtime.contains("vpay-testkit"));
    }

    #[test]
    fn scan_finds_tokens_across_wrapped_lines() {
        let text = "Err(ProviderError::NotImplemented(\n    \"orange_money::parse_callback\",\n))";
        assert_eq!(
            scan_not_implemented(text),
            vec!["orange_money::parse_callback"]
        );
    }

    #[test]
    fn scan_ignores_match_arms_and_the_enum_declaration() {
        let text = "NotImplemented(&'static str),\nErr(ProviderError::NotImplemented(_)) => {}";
        assert!(scan_not_implemented(text).is_empty());
    }

    #[test]
    fn scan_finds_several_tokens_in_one_file() {
        let text = r#"NotImplemented("a::b") NotImplemented(
            "c::d"
        )"#;
        assert_eq!(scan_not_implemented(text), vec!["a::b", "c::d"]);
    }

    /// The declaration list is read from one named section, and stops at the
    /// next heading — a token listed under a *later* section is not
    /// declared, because that section is not the one `AGENTS.md` points at.
    #[test]
    fn the_declared_list_is_the_named_section_and_nothing_after_it() {
        let status = format!(
            "# Status\n\nSome prose naming `ghost::token` in passing.\n\n\
             {STATUS_TOKEN_HEADING}\n\n\
             Every token below appears verbatim in the source.\n\n\
             - `mtn_momo::refund`\n- `orange_money::submit`\n\n\
             ### Adapters\n\n- `later::section`\n"
        );
        let declared = declared_tokens(&status).expect("the section is present");
        assert_eq!(
            declared,
            BTreeSet::from([
                "mtn_momo::refund".to_owned(),
                "orange_money::submit".to_owned()
            ]),
            "prose mentions and later sections declare nothing"
        );
    }

    /// A renamed or deleted section is a hard error, not an empty list: an
    /// empty list would fail every token at once with a message that never
    /// mentions the heading.
    #[test]
    fn a_status_page_without_the_section_is_itself_the_failure() {
        let error = declared_tokens("# Status\n\nNothing here.\n")
            .expect_err("a missing section must be reported");
        assert!(error.contains(STATUS_TOKEN_HEADING), "{error}");
    }

    /// The delegation check finds the `#[from]` variants and the methods that
    /// swallow them, and finds nothing when every arm is present.
    ///
    /// Both directions, for the reason [`the_status_check_fails_in_both_directions`]
    /// gives: a check that never fires is indistinguishable from one that
    /// cannot.
    #[test]
    fn a_from_variant_missing_a_classify_arm_is_reported() {
        let delegating = searchable(
            r#"
            pub enum ApiError {
                #[error("db")]
                Db(#[from] DbError),
                #[error("internal: {0}")]
                Internal(String),
            }
            impl Classify for ApiError {
                fn category(&self) -> Category {
                    match self {
                        Self::Db(e) => e.category(),
                        Self::Internal(_) => Category::Internal,
                    }
                }
                fn code(&self) -> &'static str {
                    match self {
                        Self::Db(e) => e.code(),
                        _ => "internal",
                    }
                }
            }
            "#,
        );
        assert_eq!(
            from_variants(&delegating, "ApiError"),
            vec!["Db".to_owned()]
        );
        assert!(undelegated_from_variants(&delegating, "ApiError").is_empty());

        let swallowing = delegating.replace("Self::Db(e) => e.code(), ", "");
        assert_eq!(
            undelegated_from_variants(&swallowing, "ApiError"),
            vec![("code".to_owned(), "Db".to_owned())],
            "a `_ =>` arm answering for a `#[from]` leaf must be reported"
        );
    }

    /// Discriminating on `self` without writing `match self` does not exempt
    /// a `Classify` method from naming every `#[from]` leaf.
    ///
    /// This is the evasion the first version of the check allowed: an `if
    /// let` ladder, a `matches!` and a `match *self` all answer differently
    /// per variant, and the trailing `else`/`false` answers for an unnamed
    /// leaf exactly as a `_ =>` arm would — but none of them contain the
    /// literal `match self`, so the method was skipped and the leaf's own
    /// `code`/`retry`/`severity` were silently replaced by the category
    /// default. Narrowing [`SELF_DISCRIMINATING_FORMS`] back to `match self`
    /// makes every assertion below fail.
    #[test]
    fn a_from_variant_swallowed_by_an_if_let_ladder_is_reported() {
        // `Db` is named; `Ledger` — also `#[from]` — is answered for by the
        // trailing `else`, by the `false` arm and by the `_ =>` respectively.
        let evading = searchable(
            r#"
            pub enum JobError {
                #[error("db")]
                Db(#[from] DbError),
                #[error("ledger")]
                Ledger(#[from] LedgerError),
                #[error("payload")]
                Payload(String),
            }
            impl Classify for JobError {
                fn category(&self) -> Category {
                    if let Self::Db(e) = self {
                        e.category()
                    } else {
                        Category::Internal
                    }
                }
                fn retry(&self) -> Retry {
                    if matches!(self, Self::Db(_)) {
                        Retry::AfterBackoff
                    } else {
                        Retry::Never
                    }
                }
                fn severity(&self) -> Severity {
                    match *self {
                        Self::Db(ref e) => e.severity(),
                        _ => Severity::Warn,
                    }
                }
            }
            "#,
        );
        assert_eq!(
            from_variants(&evading, "JobError"),
            vec!["Db".to_owned(), "Ledger".to_owned()],
            "both `#[from]` variants must be found before the delegation check runs"
        );
        assert_eq!(
            undelegated_from_variants(&evading, "JobError"),
            vec![
                ("category".to_owned(), "Ledger".to_owned()),
                ("retry".to_owned(), "Ledger".to_owned()),
                ("severity".to_owned(), "Ledger".to_owned()),
            ],
            "an `if let` / `matches!` / `match *self` ladder that omits a \
             `#[from]` leaf must be reported, not skipped"
        );
    }

    /// A `Classify` method that answers the same thing for every variant has
    /// no wildcard to hide in, so it is not required to enumerate them.
    ///
    /// `vpay_provider::RailFailure` is the real instance: both of its
    /// `#[from]` variants are `Category::Rail` and its `category` is one
    /// line with no `match`.
    #[test]
    fn a_classify_method_without_a_match_is_not_required_to_enumerate_variants() {
        let text = searchable(
            r#"
            pub enum RailFailure {
                #[error("sending the request")]
                Http(#[from] reqwest::Error),
                #[error("reading the response")]
                Body(#[from] http::HttpBodyError),
            }
            impl vpay_core::Classify for RailFailure {
                fn category(&self) -> vpay_core::Category {
                    vpay_core::Category::Rail
                }
            }
            "#,
        );
        assert_eq!(from_variants(&text, "RailFailure"), vec!["Http", "Body"]);
        assert!(undelegated_from_variants(&text, "RailFailure").is_empty());
    }

    /// The two *inputs* `verify_status` compares, over synthetic sources —
    /// that `scan_not_implemented` sees an undeclared token and that
    /// `declared_tokens` sees a bullet no code carries.
    ///
    /// It stops there: the comparison itself is re-implemented in the body
    /// below, so this test passes whatever `verify_status` does with the two
    /// sets — deleting the docs→code half of it outright leaves this green.
    /// [`verify_status_reports_both_directions_from_the_gate_itself`] is the
    /// one that reads what the gate prints.
    #[test]
    fn the_status_check_fails_in_both_directions() {
        let status = format!("{STATUS_TOKEN_HEADING}\n\n- `built::already`\n");
        let declared = declared_tokens(&status).expect("the section is present");

        // Direction 1: the code carries a token the page does not declare.
        let found = scan_not_implemented(&searchable(
            "fn f() { Err(ProviderError::NotImplemented(\"new::gap\")) }",
        ));
        assert!(
            found.iter().any(|token| !declared.contains(token)),
            "an undeclared token in shipping code must be visible to the check"
        );

        // Direction 2: the page declares a token no code carries — what
        // happens every time something is built and the bullet is forgotten.
        let found: BTreeSet<String> = found.into_iter().collect();
        assert!(
            declared.iter().any(|token| !found.contains(token)),
            "a declared token that no shipping code carries must be visible to the check"
        );
    }

    /// Both directions again, this time through `verify_status` itself over
    /// a two-file tree on disk.
    ///
    /// [`the_status_check_fails_in_both_directions`] compares the two sets a
    /// second time in its own body, which is exactly the shape that cannot
    /// notice the comparison going missing. This one asserts on the message
    /// the gate prints, so removing either half of it fails here.
    #[test]
    fn verify_status_reports_both_directions_from_the_gate_itself() {
        let dir = TempDir::new("verify-status");
        let root = dir.path();
        let src = root.join("backends/crates/probe/src");
        fs::create_dir_all(&src).expect("the temp tree is creatable");
        fs::create_dir_all(root.join("schemas")).expect("the temp tree is creatable");
        fs::write(
            src.join("lib.rs"),
            "fn f() { Err(ProviderError::NotImplemented(\"new::gap\")) }\n",
        )
        .expect("the source file is writable");

        // One token in code the page does not declare, one bullet on the
        // page no code carries. A gate missing either half reports one.
        fs::write(
            root.join(STATUS_DATA),
            format!("{STATUS_TOKEN_HEADING}\n\n- `built::already`\n"),
        )
        .expect("the status page is writable");
        let error = verify_status(root).expect_err("both halves are wrong");
        assert!(
            error.contains(&format!("missing from {STATUS_DATA}")) && error.contains("new::gap"),
            "the code→docs half must name the undeclared token: {error}"
        );
        assert!(
            error.contains("no shipping code carries them") && error.contains("built::already"),
            "the docs→code half must name the stale bullet: {error}"
        );

        // And the corrected page passes, so neither half fires on nothing.
        fs::write(
            root.join(STATUS_DATA),
            format!("{STATUS_TOKEN_HEADING}\n\n- `new::gap`\n"),
        )
        .expect("the status page is writable");
        verify_status(root).expect("a page that matches the code passes");
    }

    /// The third direction: a token that names one rail and lives in another
    /// adapter, with a status page that matches the code exactly.
    ///
    /// This is the configuration
    /// [`verify_status_reports_both_directions_from_the_gate_itself`] cannot
    /// see and, until 2026-09-15, neither could the gate. Both string sets
    /// agree — `rail_a::refund` is carried and declared — so the two
    /// directions above are satisfied while `rail_b`'s adapter is the crate
    /// carrying it and `rail_b` has no gap on the page at all. Measured on the
    /// real tree before the rule existed: `verify-status` printed *"ok — 1
    /// unimplemented item(s)"*.
    ///
    /// The second half is the one that keeps the rule from being a rule about
    /// characters: the same token in its *own* adapter passes, so this cannot
    /// be satisfied by refusing every rail-prefixed token.
    #[test]
    fn a_token_naming_another_rail_is_refused_however_well_the_page_matches() {
        let dir = TempDir::new("verify-status-rails");
        let root = dir.path();
        let a = root.join("backends/crates/vpay-adapter-rail-a/src");
        let b = root.join("backends/crates/vpay-adapter-rail-b/src");
        fs::create_dir_all(&a).expect("the temp tree is creatable");
        fs::create_dir_all(&b).expect("the temp tree is creatable");
        fs::create_dir_all(root.join("schemas")).expect("the temp tree is creatable");
        fs::write(
            root.join(STATUS_DATA),
            format!("{STATUS_TOKEN_HEADING}\n\n- `rail_a::refund`\n"),
        )
        .expect("the status page is writable");

        let body = "fn f() { Err(ProviderError::NotImplemented(\"rail_a::refund\")) }\n";
        fs::write(b.join("lib.rs"), body).expect("the source file is writable");
        let error = verify_status(root).expect_err("rail_b may not answer rail_a's token");
        assert!(
            error.contains("name one rail and are carried by another crate")
                && error.contains("rail_a::refund")
                && error.contains("vpay-adapter-rail-b"),
            "the message must name the token and the crate that stole it: {error}"
        );

        // The same token, in the adapter whose code it names, is the ordinary
        // case and must pass.
        fs::remove_file(b.join("lib.rs")).expect("the temp tree is writable");
        fs::write(a.join("lib.rs"), body).expect("the source file is writable");
        verify_status(root).expect("a rail declaring its own gap is the whole point");
    }

    /// A token inside a `#[cfg(test)]` module is a fixture and declares
    /// nothing — `vpay-worker`'s error tests build one to assert how it
    /// classifies. Counting it would force `docs/status.md` to advertise a
    /// gap that does not exist.
    #[test]
    fn a_token_in_test_code_is_not_a_shipping_claim() {
        let text = "#[cfg(test)]\nmod tests {\n    \
                    const E: E = ProviderError::NotImplemented(\"mtn_momo::submit\");\n}\n";
        assert!(
            scan_not_implemented(&searchable(text)).is_empty(),
            "a token declared under #[cfg(test)] is a fixture"
        );
        // And the same token outside the module still counts.
        let shipping = format!("fn f() {{ Err(ProviderError::NotImplemented(\"a::b\")) }}\n{text}");
        assert_eq!(
            scan_not_implemented(&searchable(&shipping)),
            vec!["a::b"],
            "only the shipping occurrence is a claim"
        );
    }

    /// A doc comment quoting a token declares nothing either — the same
    /// reason `verify-errors` strips comments before looking for `impl
    /// Classify`.
    #[test]
    fn a_token_quoted_in_a_comment_is_not_a_shipping_claim() {
        let text = "/// Returns `ProviderError::NotImplemented(\"doc::only\")` one day.\n\
                    /* NotImplemented(\"block::comment\") */\nfn f() {}\n";
        assert!(scan_not_implemented(&searchable(text)).is_empty());
    }

    /// The characterising test for the four *non-code* places a token can be
    /// written. `searchable` handled two of them (a leading `///`/`//` line
    /// and a `/* */` block); the other two counted as shipping code, so an
    /// adapter that explained its gap in a trailing comment, or a fixture
    /// that carried the token in a string literal, forced a phantom bullet
    /// into `docs/status.md` — or, worse, got the honest prose deleted to
    /// keep the gate green.
    #[test]
    fn a_token_outside_code_is_never_a_shipping_claim() {
        let text = concat!(
            "//! ProviderError::NotImplemented(\"module::doc\")\n",
            "/// ProviderError::NotImplemented(\"item::doc\")\n",
            "// ProviderError::NotImplemented(\"line::comment\")\n",
            "/* ProviderError::NotImplemented(\"block::comment\") */\n",
            "fn f() {\n",
            "    let _ = 1; // ProviderError::NotImplemented(\"trailing::comment\")\n",
            "    let _ = \"ProviderError::NotImplemented(\\\"string::literal\\\")\";\n",
            "    let _ = r#\"ProviderError::NotImplemented(\"raw::string\")\"#;\n",
            "}\n",
        );
        assert_eq!(
            scan_not_implemented(&searchable(text)),
            Vec::<String>::new(),
            "a token that is only ever mentioned in prose or data is not code"
        );
    }

    /// The six shapes that tell a lexer from a pair of `contains` calls.
    /// Each one is a place where the naive reading of the *other* three
    /// states is wrong, and four of them fail in the dangerous direction —
    /// they delete live code, so the gate passes by finding nothing.
    #[test]
    fn the_lexer_tells_the_four_states_apart() {
        // 1. A comment containing a quote opens no string: the code after it
        //    must still be visible. An *odd* number of `"` is the shape that
        //    matters — a lexer that let a comment end at a quote would read
        //    from there to the next `"` in the file as one literal and
        //    swallow the call underneath. The apostrophe rides along, because
        //    a char-literal reader makes the same mistake with `isn't`.
        let text = "// the rope is 6\" long, and it isn't a string\n\
                    Err(ProviderError::NotImplemented(\"after::comment\"))";
        assert_eq!(
            scan_not_implemented(&searchable(text)),
            vec!["after::comment"],
            "a `\"` or a `'` in a comment must not swallow the code after it"
        );

        // 2. A string containing `//` opens no comment: the rest of the line
        //    is code. This is the case the old line-based stripper refused
        //    to risk, and the reason it left trailing comments alone.
        let text = "let u = \"https://example.test\"; \
                    Err(ProviderError::NotImplemented(\"after::url\"))";
        assert_eq!(
            scan_not_implemented(&searchable(text)),
            vec!["after::url"],
            "a URL's `//` is not a comment"
        );

        // 3. `*/` inside a raw string closes no block comment.
        let text = "let r = r#\"a */ b\"#; Err(ProviderError::NotImplemented(\"after::raw\"))";
        assert_eq!(
            scan_not_implemented(&searchable(text)),
            vec!["after::raw"],
            "`*/` inside a raw string closes nothing"
        );

        // 4. A character literal that *is* a quote opens no string.
        let text = "let q = '\"'; Err(ProviderError::NotImplemented(\"after::char\"))";
        assert_eq!(
            scan_not_implemented(&searchable(text)),
            vec!["after::char"],
            "`'\"'` is a character, not a quote"
        );

        // 5. A doc comment ends at its newline; the code under it counts.
        let text = "/// ProviderError::NotImplemented(\"doc::only\")\n\
                    fn f() { Err(ProviderError::NotImplemented(\"real::gap\")) }";
        assert_eq!(
            scan_not_implemented(&searchable(text)),
            vec!["real::gap"],
            "the doc line is prose; the line under it is the claim"
        );

        // 6. Block comments nest, as Rust's do. The token sits in the
        //    *tail* of the outer comment, after the inner one has closed:
        //    a lexer that stopped at the first `*/` would hand that tail to
        //    the scanner as code and report a gap nothing has.
        let text = "/* outer /* inner */ ProviderError::NotImplemented(\"prose::tail\") */ \
                    Err(ProviderError::NotImplemented(\"after::nested\"))";
        assert_eq!(
            scan_not_implemented(&searchable(text)),
            vec!["after::nested"],
            "an inner `*/` closes the inner comment only"
        );
    }

    /// A lifetime is not a character literal. Reading `'static` as one would
    /// swallow everything up to the next `'` in the file — the
    /// delete-too-much failure, which passes the gate silently.
    #[test]
    fn a_lifetime_is_not_a_character_literal() {
        let text = "fn f<'a>(_: &'a str) -> Never { \
                    Err(ProviderError::NotImplemented(\"after::lifetime\")) }";
        assert_eq!(
            scan_not_implemented(&searchable(text)),
            vec!["after::lifetime"]
        );
        assert_eq!(end_of_literal(&"'a>".chars().collect::<Vec<_>>(), 0), None);
        assert_eq!(
            end_of_char_literal(&"'\\''".chars().collect::<Vec<_>>(), 0),
            Some(4)
        );
    }

    /// `#[doc = "…"]` is the attribute spelling of a doc comment, and a token
    /// inside one is the same prose by another syntax.
    #[test]
    fn a_token_in_a_doc_attribute_is_not_a_shipping_claim() {
        let text = "#[doc = r#\"Returns ProviderError::NotImplemented(\"attr::only\") one day.\"#]\n\
                    fn f() {}\n";
        assert!(scan_not_implemented(&searchable(text)).is_empty());
    }

    /// The scanner reads the token out of the literal the call actually
    /// carries, raw or not — and a prefixed literal elsewhere in the line is
    /// still skipped over rather than read.
    #[test]
    fn the_token_is_read_from_the_calls_own_literal() {
        let text = "let b = b\"NotImplemented(\\\"byte::string\\\")\"; \
                    Err(ProviderError::NotImplemented(r\"raw::arg\"))";
        assert_eq!(scan_not_implemented(&searchable(text)), vec!["raw::arg"]);
    }

    /// `verify-docs` counts `///` lines, so its stripper must leave them
    /// alone while the gates' stripper removes them. One lexer, two modes;
    /// this is the test that keeps the modes from collapsing into each other.
    #[test]
    fn only_the_gates_stripper_removes_doc_lines() {
        let text = "/// doc\n/* block */\nfn f() {}\n";
        assert!(strip_block_comments(text).contains("/// doc"));
        assert!(!strip_block_comments(text).contains("block"));
        assert!(!strip_comments(text).contains("doc"));
    }

    /// A synthetic `cargo metadata` document: two shipping binaries, a
    /// library each links, and a test-only crate reachable through whichever
    /// edge kind the caller asks for.
    ///
    /// Synthetic rather than this workspace's own metadata on purpose — the
    /// graphs that matter are the ones this repository must never grow, and a
    /// test that could only observe the current graph would pass forever
    /// without proving the walk works.
    fn synthetic_metadata(lib_to_wiremock_kind: &str, app_to_testkit_kind: &str) -> Value {
        let kind = |k: &str| {
            if k == "normal" { json!(null) } else { json!(k) }
        };
        json!({
            "workspace_members": ["app 0.1.0 (path+file:///app)", "lib 0.1.0 (path+file:///lib)"],
            "packages": [
                { "id": "app 0.1.0 (path+file:///app)", "name": "vpay-server", "dependencies": [
                    { "name": "lib", "kind": null },
                    { "name": "vpay-testkit", "kind": kind(app_to_testkit_kind) }
                ]},
                { "id": "lib 0.1.0 (path+file:///lib)", "name": "lib", "dependencies": [
                    { "name": "wiremock", "kind": kind(lib_to_wiremock_kind) }
                ]},
                { "id": "tk 0.1.0 (path+file:///tk)", "name": "vpay-testkit", "dependencies": [] },
                { "id": "wm 0.1.0 (registry+wiremock)", "name": "wiremock", "dependencies": [] }
            ],
            "resolve": { "nodes": [
                { "id": "app 0.1.0 (path+file:///app)", "deps": [
                    { "pkg": "lib 0.1.0 (path+file:///lib)", "dep_kinds": [{ "kind": null }] },
                    { "pkg": "tk 0.1.0 (path+file:///tk)",
                      "dep_kinds": [{ "kind": kind(app_to_testkit_kind) }] }
                ]},
                { "id": "lib 0.1.0 (path+file:///lib)", "deps": [
                    { "pkg": "wm 0.1.0 (registry+wiremock)",
                      "dep_kinds": [{ "kind": kind(lib_to_wiremock_kind) }] }
                ]},
                { "id": "tk 0.1.0 (path+file:///tk)", "deps": [] },
                { "id": "wm 0.1.0 (registry+wiremock)", "deps": [] }
            ]}
        })
    }

    /// The case the manifest scan alone could never see: the double is two
    /// hops away, and neither app manifest mentions it.
    #[test]
    fn a_double_reachable_through_a_library_is_a_violation() {
        let metadata = synthetic_metadata("normal", "dev");
        let problems = test_only_reachable_from(&metadata, &["vpay-server"]);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems
                .first()
                .is_some_and(|p| p.contains("`wiremock` is reachable from `vpay-server`")),
            "{problems:?}"
        );
    }

    /// And the permission ADR-0006 actually grants: the same crates, through
    /// dev edges, are fine — that is how every test in this workspace uses
    /// them.
    #[test]
    fn the_same_crates_behind_dev_edges_are_not_a_violation() {
        let metadata = synthetic_metadata("dev", "dev");
        assert!(
            test_only_reachable_from(&metadata, &["vpay-server"]).is_empty(),
            "a dev-dependency is not linked into the binary"
        );
    }

    /// A build-dependency runs at compile time and ships in nothing — the
    /// same line the manifest scan draws by ignoring `[build-dependencies]`.
    #[test]
    fn a_build_dependency_is_not_a_shipping_edge() {
        let metadata = synthetic_metadata("build", "dev");
        assert!(test_only_reachable_from(&metadata, &["vpay-server"]).is_empty());
    }

    /// A direct non-dev edge onto the testkit is caught too, and the whole
    /// subtree behind it with it.
    #[test]
    fn a_direct_runtime_edge_onto_the_testkit_is_a_violation() {
        let metadata = synthetic_metadata("dev", "normal");
        let problems = test_only_reachable_from(&metadata, &["vpay-server"]);
        assert!(
            problems
                .iter()
                .any(|p| p.contains("`vpay-testkit` is reachable")),
            "{problems:?}"
        );
    }

    /// A renamed or deleted binary must fail loudly. A check that silently
    /// stops checking is worse than no check, because the green tick is still
    /// there.
    #[test]
    fn a_shipping_binary_missing_from_the_graph_is_itself_a_failure() {
        let metadata = synthetic_metadata("normal", "dev");
        let problems = test_only_reachable_from(&metadata, &["vpay-renamed-server"]);
        assert!(
            problems
                .iter()
                .any(|p| p.contains("not in the resolve graph")),
            "{problems:?}"
        );
    }

    /// The half the reachability walk cannot see, and the exact shape of the
    /// defect that motivated this: `wiremock` as a *runtime* dependency of a
    /// crate the binaries only reach through dev edges.
    #[test]
    fn a_test_only_crate_under_dependencies_is_a_violation_even_when_unreachable() {
        let metadata = json!({
            "workspace_members": ["tk 0.1.0 (path+file:///tk)"],
            "packages": [
                { "id": "tk 0.1.0 (path+file:///tk)", "name": "vpay-testkit", "dependencies": [
                    { "name": "wiremock", "kind": null },
                    { "name": "testcontainers", "kind": null }
                ]}
            ],
            "resolve": { "nodes": [] }
        });

        let problems = test_only_declared_by_a_workspace_member(&metadata);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems
                .first()
                .is_some_and(|p| p.contains("`vpay-testkit` lists test-only crate `wiremock`")),
            "{problems:?}"
        );
        // `testcontainers` is allowlisted for this member: starting a real
        // container is what the testkit is *for*, and a container is not a
        // double (ADR-0006).
    }

    /// The same crate under `[dev-dependencies]` is the permitted shape, in
    /// every member.
    #[test]
    fn a_test_only_crate_under_dev_dependencies_is_permitted() {
        let metadata = json!({
            "workspace_members": ["x 0.1.0 (path+file:///x)"],
            "packages": [
                { "id": "x 0.1.0 (path+file:///x)", "name": "vpay-api", "dependencies": [
                    { "name": "wiremock", "kind": "dev" },
                    { "name": "testcontainers", "kind": "dev" }
                ]}
            ],
            "resolve": { "nodes": [] }
        });
        assert!(test_only_declared_by_a_workspace_member(&metadata).is_empty());
    }

    /// The allowlist is a pair, not a crate: `testcontainers` is permitted at
    /// runtime *in the testkit*, and nowhere else.
    #[test]
    fn the_runtime_allowlist_is_scoped_to_the_member_it_names() {
        let metadata = json!({
            "workspace_members": ["x 0.1.0 (path+file:///x)"],
            "packages": [
                { "id": "x 0.1.0 (path+file:///x)", "name": "vpay-db", "dependencies": [
                    { "name": "testcontainers", "kind": null }
                ]}
            ],
            "resolve": { "nodes": [] }
        });
        let problems = test_only_declared_by_a_workspace_member(&metadata);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems
                .first()
                .is_some_and(|p| p.contains("`vpay-db` lists test-only crate `testcontainers`")),
            "{problems:?}"
        );
    }

    /// A metadata document with no resolve graph means the walk did not run.
    /// It must not read as "nothing found".
    #[test]
    fn a_document_with_no_resolve_graph_is_a_failure_not_a_pass() {
        let problems = test_only_reachable_from(&json!({ "packages": [] }), &["vpay-server"]);
        assert!(
            !problems.is_empty(),
            "a check that cannot run must not pass"
        );
    }

    #[test]
    fn a_runtime_testkit_dependency_is_visible_to_the_check() {
        let manifest = "[dependencies]\nvpay-testkit = { path = \"x\" }\n";
        let runtime = runtime_dependency_section(manifest);
        assert!(runtime.contains("vpay-testkit"));
    }

    /// A shipping binary that opens its pool with `connect_lazy` is a
    /// violation; the same call under `#[cfg(test)]`, or merely named in a
    /// comment, is not.
    ///
    /// Driven over a synthetic file because the real scan reads
    /// `backends/apps`, and the only honest way to watch this fire is to
    /// hand it a file that breaks the rule rather than to break a binary.
    /// The `#[cfg(test)]` and comment halves are what keep the guard from
    /// being reverted the first time it cries wolf at `vpay-server`'s own
    /// CLI tests.
    #[test]
    fn a_binary_that_opens_its_pool_lazily_is_a_violation() {
        let shipping = "\
async fn run() -> anyhow::Result<()> {
    let repositories = vpay_db::connect_lazy(&args.database_url, TIMEOUT)?;
    Ok(())
}
";
        let problems = app_source_violations(shipping);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems.first().is_some_and(|p| p.contains("connect_lazy")),
            "{problems:?}"
        );

        let tested_and_documented = "\
/// The pool is opened eagerly, never with `connect_lazy`.
async fn run() -> anyhow::Result<()> {
    // eagerly, not vpay_db::connect_lazy — see ADR-0006
    let repositories = vpay_db::connect(&args.database_url).await?; // not connect_lazy
    Ok(())
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn an_unreachable_database_is_a_503() {
        let repositories = vpay_db::connect_lazy(\"postgres://x:1/y\", TIMEOUT)?;
    }
}
";
        assert!(
            app_source_violations(tested_and_documented).is_empty(),
            "a comment naming the function — leading or trailing, which the line-based \
             stripper this replaced could not tell apart — and a call under `#[cfg(test)]`, \
             are not calls from a shipping path"
        );
    }

    /// The stub-adapter half of the same scan still matches raw text —
    /// including a comment, because there is no such code path to describe.
    #[test]
    fn a_stub_adapter_named_anywhere_in_a_binary_is_a_violation() {
        let problems = app_source_violations("// we could wire a MockAdapter here for local dev\n");
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems.first().is_some_and(|p| p.contains("MockAdapter")),
            "{problems:?}"
        );
    }

    // ------------------------------------------------------- verify-errors ---

    fn error_types(source: &str) -> Vec<String> {
        scan_error_types(&searchable(source))
    }

    fn classifies(source: &str, name: &str) -> bool {
        has_classify_impl(&searchable(source), name)
    }

    #[test]
    fn scan_finds_a_pub_error_enum_through_derives_and_doc_comments() {
        let source = "\
/// Everything the ledger can refuse to do.
///
/// Not `pub enum NotThisOne` — this line is a comment.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum LedgerError {
    #[error(\"unbalanced\")]
    Unbalanced,
}
";
        assert_eq!(error_types(source), vec!["LedgerError"]);
    }

    #[test]
    fn scan_finds_pub_error_structs_and_rejections() {
        let source =
            "pub struct UnknownCurrencyError(String);\npub enum AuthRejection { MissingHeader }";
        assert_eq!(
            error_types(source),
            vec!["AuthRejection", "UnknownCurrencyError"]
        );
    }

    #[test]
    fn scan_finds_a_thiserror_type_whose_name_says_nothing() {
        // The type that was invisible to a suffix-only scan: it derives
        // `thiserror::Error`, crosses the boundary, and reaches a merchant
        // through the same envelope as everything else.
        let source = "\
#[derive(Debug, thiserror::Error)]
#[error(\"unknown currency: {0}\")]
pub struct UnknownCurrency(pub String);
";
        assert_eq!(error_types(source), vec!["UnknownCurrency"]);
    }

    #[test]
    fn a_bare_error_derive_counts_as_well_as_the_qualified_one() {
        // `use thiserror::Error;` then `#[derive(Error)]` is the other
        // spelling, and it is just as much an error type.
        assert_eq!(
            error_types("#[derive(Debug, Error)]\npub enum Whatever { A }"),
            vec!["Whatever"]
        );
    }

    #[test]
    fn a_derive_that_is_not_error_does_not_make_a_type_an_error() {
        for source in [
            "#[derive(Debug, Clone, Serialize)]\npub struct Money(i64);",
            // Not `Error`: the final path segment has to match exactly, or
            // every `ErrorKind`-ish helper type would demand a `Classify`.
            "#[derive(Debug, thiserror::ErrorKind)]\npub enum Whatever { A }",
            // An attribute that is not a derive at all.
            "#[non_exhaustive]\npub struct Money(i64);",
        ] {
            assert!(error_types(source).is_empty(), "matched: {source}");
        }
    }

    #[test]
    fn a_derive_on_an_earlier_item_does_not_bleed_onto_a_later_one() {
        let source = "\
#[derive(Debug, thiserror::Error)]
pub enum RealError { A }

pub struct Innocent(i64);
";
        assert_eq!(error_types(source), vec!["RealError"]);
    }

    #[test]
    fn a_block_comment_neither_declares_nor_classifies() {
        // Same rule as line comments: the check must not be satisfiable, or
        // trippable, by writing about the code.
        let commented_impl = "/* impl Classify for LedgerError {} */\npub enum LedgerError { A }";
        assert!(!classifies(commented_impl, "LedgerError"));

        let commented_decl = "/*\n#[derive(thiserror::Error)]\npub enum GhostError {}\n*/";
        assert!(error_types(commented_decl).is_empty());

        // A `/*` inside a string literal opens no comment, so the
        // declaration after it is still found.
        let in_a_string = "const GLOB: &str = \"/*\";\npub enum RealError { A }";
        assert_eq!(error_types(in_a_string), vec!["RealError"]);
    }

    #[test]
    fn a_type_declared_inside_a_cfg_test_module_needs_no_classification() {
        // It reaches no boundary, so requiring an impl for it would be noise
        // — and `vpay-core`'s own test module declares exactly this shape.
        let source = "\
#[cfg(test)]
mod tests {
    #[derive(Debug, thiserror::Error)]
    #[error(\"leaf\")]
    pub struct Leaf(&'static str);

    pub enum WrapperError { A }
}
";
        assert!(error_types(source).is_empty());
    }

    #[test]
    fn an_impl_gated_on_any_test_does_not_classify_anything() {
        // The exact spelling a reviewer used to slip past the literal
        // `#[cfg(test)]` match: gated on `any(test, ..)`, compiled only
        // under `cargo test`, so absent from every production build.
        let text = "pub struct Probe;\n\
                    #[cfg(any(test, feature = \"unused\"))]\n\
                    impl vpay_core::Classify for Probe { fn category(&self) -> C { C::Internal } }\n";
        assert!(!has_classify_impl(&searchable(text), "Probe"));
        let text = "pub struct Probe;\n\
                    #[cfg(all(test, unix))]\n\
                    impl vpay_core::Classify for Probe { fn category(&self) -> C { C::Internal } }\n";
        assert!(!has_classify_impl(&searchable(text), "Probe"));
    }

    #[test]
    fn an_impl_gated_on_not_test_is_production_code_and_classifies() {
        let text = "pub struct Probe;\n\
                    #[cfg(not(test))]\n\
                    impl vpay_core::Classify for Probe { fn category(&self) -> C { C::Internal } }\n";
        assert!(has_classify_impl(&searchable(text), "Probe"));
    }

    #[test]
    fn an_impl_inside_a_cfg_test_module_does_not_classify_anything() {
        // The direction that matters: an impl that only exists under
        // `cargo test` satisfies no caller in production, so it must not
        // satisfy the check either.
        let source = "\
pub enum LedgerError { A }

#[cfg(test)]
mod tests {
    impl vpay_core::Classify for LedgerError {}
}
";
        assert_eq!(error_types(source), vec!["LedgerError"]);
        assert!(!classifies(source, "LedgerError"));
    }

    #[test]
    fn an_unbalanced_brace_in_a_test_string_does_not_swallow_the_rest_of_the_file() {
        // A real line from `vpay-api`'s tests. Counting braces without
        // skipping string literals would delete everything after it —
        // including live declarations — and the check would pass by finding
        // nothing.
        let source = "\
#[cfg(test)]
mod tests {
    fn t() {
        let _ = serde_json::from_str::<Payload>(\"{\");
    }
}

pub enum RealError { A }
";
        assert_eq!(error_types(source), vec!["RealError"]);
    }

    #[test]
    fn a_cfg_test_item_with_no_block_ends_at_its_semicolon() {
        let source = "\
#[cfg(test)]
use something::Else;

pub enum RealError { A }
";
        assert_eq!(error_types(source), vec!["RealError"]);
    }

    #[test]
    fn scan_ignores_types_that_are_not_named_as_errors() {
        let source = "pub enum Foo { A }\npub struct Money(i64);\npub enum PaymentIntentStatus {}";
        assert!(error_types(source).is_empty());
    }

    #[test]
    fn scan_ignores_non_pub_error_types() {
        // A `pub(crate)` or private error reaches no boundary, so nothing has
        // to classify it.
        let source = "pub(crate) enum InternalError { A }\nenum PrivateError { B }";
        assert!(error_types(source).is_empty());
    }

    #[test]
    fn scan_survives_a_rustfmt_wrapped_declaration() {
        let source = "pub\n    enum   WrappedError\n{\n}";
        assert_eq!(error_types(source), vec!["WrappedError"]);
    }

    #[test]
    fn all_three_impl_spellings_count_as_classification() {
        for source in [
            "impl Classify for LedgerError {\n    fn category(&self) -> Category { todo }\n}",
            "impl vpay_core::Classify for LedgerError {}",
            "impl vpay_core::error::Classify for LedgerError {}",
            "impl crate::error::Classify for LedgerError {}",
        ] {
            assert!(classifies(source, "LedgerError"), "not matched: {source}");
        }
    }

    #[test]
    fn an_impl_for_a_longer_name_does_not_classify_the_shorter_one() {
        let source = "impl vpay_core::Classify for LedgerErrorKind {}";
        assert!(!classifies(source, "LedgerError"));
        assert!(classifies(source, "LedgerErrorKind"));
    }

    #[test]
    fn a_doc_comment_mentioning_the_impl_does_not_classify_anything() {
        // The check must not be satisfiable by writing about the impl.
        let source = "/// See `impl Classify for LedgerError` in the ADR.\npub enum LedgerError {}";
        assert!(!classifies(source, "LedgerError"));
    }

    #[test]
    fn an_unrelated_trait_impl_does_not_classify() {
        let source = "impl IntoResponse for AuthRejection {}\nimpl Display for AuthRejection {}";
        assert!(!classifies(source, "AuthRejection"));
    }

    #[test]
    fn a_runtime_anyhow_dependency_is_visible_to_the_check() {
        let manifest = "[dependencies]\nthiserror.workspace = true\nanyhow = \"1\"\n";
        assert!(declares_dependency(
            &runtime_dependency_section(manifest),
            "anyhow"
        ));
    }

    #[test]
    fn a_dev_only_anyhow_dependency_is_allowed() {
        let manifest = "[dependencies]\nthiserror.workspace = true\n\n[dev-dependencies]\nanyhow.workspace = true\n";
        assert!(!declares_dependency(
            &runtime_dependency_section(manifest),
            "anyhow"
        ));
    }

    #[test]
    fn a_different_crate_whose_name_starts_with_anyhow_is_not_anyhow() {
        let manifest = "[dependencies]\nanyhow-derive = \"1\"\n";
        assert!(!declares_dependency(
            &runtime_dependency_section(manifest),
            "anyhow"
        ));
    }

    #[test]
    fn the_workspace_spelling_of_a_dependency_is_recognised() {
        assert!(declares_dependency("anyhow.workspace = true", "anyhow"));
        assert!(declares_dependency(
            "anyhow = { version = \"1\" }",
            "anyhow"
        ));
    }
}

#[cfg(test)]
mod sdk_parity_tests {
    use super::*;
    use crate::signing_key_tests::TempDir;

    /// Builds a synthetic two-SDK tree: `sdks/rust` with one live `#[test]`
    /// and one `#[ignore]`d one, `sdks/nodejs` with one `it(...)`.
    ///
    /// A real directory rather than an in-memory index, because the walk
    /// (which extension is read how, which directories are skipped) is half
    /// of what this check does and an in-memory fixture would prove none of
    /// it.
    fn synthetic_sdks(label: &str) -> TempDir {
        let dir = TempDir::new(label);
        let rust = dir.path().join("sdks/rust/tests");
        let node = dir.path().join("sdks/nodejs/src");
        let vendored = dir.path().join("sdks/nodejs/node_modules/other");
        fs::create_dir_all(&rust).expect("the rust fixture directory is creatable");
        fs::create_dir_all(&node).expect("the node fixture directory is creatable");
        fs::create_dir_all(&vendored).expect("the vendored fixture directory is creatable");

        fs::write(
            rust.join("resources.rs"),
            "#[tokio::test]\n\
             async fn a_confirm_reaches_the_rail() {}\n\
             \n\
             /// Doc comment, then an attribute block.\n\
             #[test]\n\
             fn the_body_is_encoded_exactly() {}\n\
             \n\
             #[test]\n\
             #[ignore = \"not implemented: see docs/status.md\"]\n\
             fn a_refund_settles() {}\n\
             \n\
             fn a_plain_helper() {}\n",
        )
        .expect("the rust fixture is writable");

        fs::write(
            node.join("client.test.ts"),
            "describe(\"resources\", () => {\n  \
               it(\"encodes the body exactly\", async () => {});\n  \
               it.skip(\"a refund settles\", async () => {});\n  \
               it(\n    \"is wrapped across two lines\",\n    async () => {},\n  );\n  \
               it(\"authenticates a real \\`stripe\\` client end to end\", () => {});\n  \
               const submit = () => {};\n\
             });\n",
        )
        .expect("the node fixture is writable");

        fs::write(
            vendored.join("vendor.test.ts"),
            "it(\"a vendored dependency's own test\", () => {});\n",
        )
        .expect("the vendored fixture is writable");

        dir
    }

    const HEADER: &str = "| Capability | `sdks/rust` | `sdks/nodejs` |\n|---|---|---|\n";

    fn problems(dir: &TempDir, doc: &str) -> Vec<String> {
        parity_outcome(dir.path(), doc).problems
    }

    #[test]
    fn a_matrix_whose_cells_all_name_tests_that_exist_passes() {
        let dir = synthetic_sdks("parity-pass");
        let doc = format!(
            "{HEADER}\
             | confirm | ✅ `a_confirm_reaches_the_rail` | ✅ `encodes the body exactly` |\n\
             | encoding | ✅ `the_body_is_encoded_exactly` | ✅ `is wrapped across two lines` |\n"
        );
        let outcome = parity_outcome(dir.path(), &doc);
        assert!(outcome.problems.is_empty(), "{:?}", outcome.problems);
        assert_eq!(outcome.proven, 4);
        assert_eq!(outcome.gaps, 0);
    }

    /// The revert-proof property, in a unit test: rename a test in the matrix
    /// and the check names the cell that now lies.
    #[test]
    fn a_tick_naming_a_test_that_does_not_exist_fails_and_names_the_cell() {
        let dir = synthetic_sdks("parity-missing");
        let doc = format!(
            "{HEADER}| confirm | ✅ `a_confirm_reaches_the_railway` | ✅ `encodes the body exactly` |\n"
        );
        let found = problems(&dir, &doc);
        assert_eq!(found.len(), 1, "{found:?}");
        let message = found.first().map(String::as_str).unwrap_or_default();
        assert!(
            message.contains("a_confirm_reaches_the_railway"),
            "{message}"
        );
        assert!(message.contains("confirm"), "{message}");
        assert!(message.contains("sdks/rust"), "{message}");
    }

    #[test]
    fn a_blank_cell_fails() {
        let dir = synthetic_sdks("parity-blank");
        let doc = format!("{HEADER}| confirm | ✅ `a_confirm_reaches_the_rail` |  |\n");
        let found = problems(&dir, &doc);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found
                .first()
                .is_some_and(|m| m.contains("blank") && m.contains("sdks/nodejs")),
            "{found:?}"
        );
    }

    #[test]
    fn a_gap_without_a_date_fails_and_one_with_a_date_passes() {
        let dir = synthetic_sdks("parity-gap");
        let undated = format!(
            "{HEADER}| stripe authenticator | ⛔ no async-stripe equivalent | ✅ `encodes the body exactly` |\n"
        );
        let found = problems(&dir, &undated);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found.first().is_some_and(|m| m.contains("no date")),
            "{found:?}"
        );

        let dated = format!(
            "{HEADER}| stripe authenticator | ⛔ 2026-09-03 — no async-stripe equivalent (owner: SDK maintainers) | ✅ `encodes the body exactly` |\n"
        );
        let outcome = parity_outcome(dir.path(), &dated);
        assert!(outcome.problems.is_empty(), "{:?}", outcome.problems);
        assert_eq!(outcome.gaps, 1);
    }

    #[test]
    fn a_cell_that_is_neither_a_tick_nor_a_gap_fails() {
        let dir = synthetic_sdks("parity-prose");
        let doc =
            format!("{HEADER}| confirm | partly, see below | ✅ `encodes the body exactly` |\n");
        let found = problems(&dir, &doc);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found.first().is_some_and(|m| m.contains("must begin with")),
            "{found:?}"
        );
    }

    #[test]
    fn a_tick_that_names_no_test_at_all_fails() {
        let dir = synthetic_sdks("parity-empty-tick");
        let doc = format!("{HEADER}| confirm | ✅ | ✅ `encodes the body exactly` |\n");
        let found = problems(&dir, &doc);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found.first().is_some_and(|m| m.contains("names no test")),
            "{found:?}"
        );
    }

    /// A document with no matrix must fail rather than pass by checking
    /// nothing — the same failure mode `declared_tokens` guards against when
    /// its heading is renamed away.
    #[test]
    fn a_document_with_no_capability_table_fails_rather_than_passing_vacuously() {
        let dir = synthetic_sdks("parity-no-table");
        let doc = "# Parity\n\nProse only.\n\n| Gap | Owner |\n|---|---|\n| none | nobody |\n";
        let found = problems(&dir, doc);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found.first().is_some_and(|m| m.contains("no table")),
            "{found:?}"
        );
    }

    #[test]
    fn a_column_that_is_not_a_directory_fails() {
        let dir = synthetic_sdks("parity-bad-column");
        let doc = "| Capability | `sdks/kotlin` |\n|---|---|\n| confirm | ✅ `a_confirm_reaches_the_rail` |\n";
        let found = problems(&dir, doc);
        assert!(
            found.iter().any(|m| m.contains("is not a directory")),
            "{found:?}"
        );
    }

    /// An `#[ignore]`d test proves nothing (AGENTS.md rule 2), so a cell may
    /// not cite one — and `it.skip` is the TypeScript spelling of the same
    /// thing.
    #[test]
    fn an_ignored_or_skipped_test_cannot_satisfy_a_tick() {
        let dir = synthetic_sdks("parity-ignored");
        let doc = format!("{HEADER}| refunds | ✅ `a_refund_settles` | ✅ `a refund settles` |\n");
        let found = problems(&dir, &doc);
        assert_eq!(found.len(), 2, "{found:?}");
    }

    /// A Dart cell behaves exactly like the Rust/TypeScript ones: a live
    /// `test('…')` satisfies a ✅, and `skip: true` on the same test does not.
    #[test]
    fn a_dart_column_reads_test_titles_and_a_skipped_one_cannot_satisfy_a_tick() {
        let dir = TempDir::new("parity-dart");
        let flutter = dir.path().join("sdks/flutter/vpay_checkout_flutter/test");
        fs::create_dir_all(&flutter).expect("the flutter fixture directory is creatable");
        fs::write(
            flutter.join("checkout_controller_test.dart"),
            "void main() {\n  \
               group('checkout controller', () {\n    \
                 test('starts idle', () {});\n    \
                 test('reports pending, never succeeded, off a bare redirect', () {},\n      \
                   skip: true);\n  \
               });\n\
             }\n",
        )
        .expect("the flutter fixture is writable");

        let doc = "| Capability | `sdks/flutter/vpay_checkout_flutter` |\n|---|---|\n\
             | idle start | ✅ `starts idle` |\n\
             | pending outcome | ✅ `reports pending, never succeeded, off a bare redirect` |\n";
        let found = problems(&dir, doc);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found.first().is_some_and(
                |m| m.contains("reports pending, never succeeded, off a bare redirect")
            ),
            "{found:?}"
        );
    }

    /// `.dart_tool` and `build` hold generated/vendored Dart, exactly like
    /// `node_modules` holds vendored TypeScript, and must not let a
    /// dependency's own test satisfy a ✅ cell.
    #[test]
    fn dart_tool_and_build_directories_are_skipped_like_node_modules() {
        let dir = TempDir::new("parity-dart-skipped-dirs");
        let flutter = dir.path().join("sdks/flutter/vpay_checkout_flutter");
        let dart_tool = flutter.join(".dart_tool/pub/deps");
        let build = flutter.join("build/generated");
        fs::create_dir_all(&flutter).expect("the flutter fixture directory is creatable");
        fs::create_dir_all(&dart_tool).expect("the .dart_tool fixture directory is creatable");
        fs::create_dir_all(&build).expect("the build fixture directory is creatable");
        fs::write(
            dart_tool.join("vendor_test.dart"),
            "void main() { test('a vendored dependency owns this', () {}); }\n",
        )
        .expect("the .dart_tool fixture is writable");
        fs::write(
            build.join("generated_test.dart"),
            "void main() { test('generated code owns this', () {}); }\n",
        )
        .expect("the build fixture is writable");

        let doc = "| Capability | `sdks/flutter/vpay_checkout_flutter` |\n|---|---|\n\
             | vendored | ✅ `a vendored dependency owns this` |\n";
        let found = problems(&dir, doc);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found
                .first()
                .is_some_and(|m| m.contains("a vendored dependency owns this")),
            "{found:?}"
        );
    }

    /// The decisive property: calling [`verify_sdk_parity`] itself — the
    /// exact function `main()` dispatches `verify-sdk-parity` to, and the one
    /// whose `Ok`/`Err` [`main`] turns into `ExitCode::SUCCESS`/`FAILURE` —
    /// against a synthetic Flutter-shaped fixture flips from `Ok` to an `Err`
    /// naming the cell the moment the cited test gains `skip: true`.
    ///
    /// This does not shell out to the compiled binary: `repo_root` is fixed
    /// to this checkout at compile time (`env!("CARGO_MANIFEST_DIR")`), and
    /// the hard rule for this lane forbids creating anything under
    /// `sdks/flutter/` or editing the real `docs/sdks/parity.md` to fake a
    /// real invocation. Calling [`verify_sdk_parity`] directly with a
    /// synthetic `root` is the same function, with the same
    /// `Ok(())`/`Err(String)` contract `main` reads to choose an exit code,
    /// so the flip below *is* the flip `cargo run -p xtask -- verify-sdk-parity`
    /// would show, minus the process boundary a fixed compile-time root
    /// makes impossible to cross here.
    fn synthetic_flutter_fixture_root(label: &str, skip: bool) -> TempDir {
        let dir = TempDir::new(label);
        let test_dir = dir.path().join("sdks/flutter-fixture/test");
        fs::create_dir_all(&test_dir).expect("the flutter fixture directory is creatable");
        let skip_clause = if skip { ", skip: true" } else { "" };
        fs::write(
            test_dir.join("checkout_controller_test.dart"),
            format!("void main() {{\n  test('starts idle'{skip_clause}, () {{}});\n}}\n"),
        )
        .expect("the flutter fixture is writable");

        let matrix = dir.path().join(SDK_PARITY_DIR).join("matrix.md");
        if let Some(parent) = matrix.parent() {
            fs::create_dir_all(parent).expect("the matrix's directory is creatable");
        }
        fs::write(
            matrix,
            "| Capability | `sdks/flutter-fixture` |\n|---|---|\n\
             | checkout controller starts idle | ✅ `starts idle` |\n",
        )
        .expect("the parity doc fixture is writable");

        dir
    }

    #[test]
    fn dart_decisive_mutation_a_live_test_passes_verify_sdk_parity() {
        let dir = synthetic_flutter_fixture_root("dart-mutation-before", false);
        let result = verify_sdk_parity(dir.path());
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn dart_decisive_mutation_skip_true_fails_verify_sdk_parity_naming_the_cell() {
        let dir = synthetic_flutter_fixture_root("dart-mutation-after", true);
        let result = verify_sdk_parity(dir.path());
        let Err(message) = result else {
            panic!(
                "verify_sdk_parity must fail once the cited test carries `skip: true` \
                 — a reader that still collects a skipped test passes every other test \
                 this file could write, and this is the one that catches it; got {result:?}"
            );
        };
        assert!(message.contains("starts idle"), "{message}");
        assert!(
            message.contains("checkout controller starts idle"),
            "{message}"
        );
        assert!(message.contains("sdks/flutter-fixture"), "{message}");
    }

    /// A vendored dependency's tests are not this SDK's proof.
    #[test]
    fn a_test_inside_node_modules_does_not_satisfy_a_tick() {
        let dir = synthetic_sdks("parity-vendored");
        let doc = format!(
            "{HEADER}| confirm | ✅ `a_confirm_reaches_the_rail` | ✅ `a vendored dependency's own test` |\n"
        );
        let found = problems(&dir, &doc);
        assert_eq!(found.len(), 1, "{found:?}");
    }

    /// A test name containing a backtick is written with a double-backtick
    /// span; the Node SDK's live tests really do carry one.
    #[test]
    fn a_test_name_carrying_a_backtick_is_readable_from_a_double_backtick_span() {
        let dir = synthetic_sdks("parity-backtick");
        let doc = format!(
            "{HEADER}| stripe | ⛔ 2026-09-03 — no equivalent | ✅ ``authenticates a real `stripe` client end to end`` |\n"
        );
        let outcome = parity_outcome(dir.path(), &doc);
        assert!(outcome.problems.is_empty(), "{:?}", outcome.problems);
        assert_eq!(outcome.proven, 1);
    }

    #[test]
    fn a_plain_helper_function_is_not_a_test() {
        let mut names = BTreeSet::new();
        rust_test_names("fn a_plain_helper() {}\n", &mut names);
        assert!(names.is_empty());
    }

    #[test]
    fn a_member_call_and_a_longer_identifier_are_not_test_declarations() {
        let mut names = BTreeSet::new();
        ts_test_names(
            "it.each([1])(\"parameterised\", () => {});\nsubmit(\"not a test\");\nawait(\"neither\");\n",
            &mut names,
        );
        assert!(names.is_empty(), "{names:?}");
    }

    #[test]
    fn dart_test_testwidgets_and_group_titles_are_collected() {
        let mut names = BTreeSet::new();
        dart_test_names(
            "void main() {\n  \
               group('checkout controller', () {\n    \
                 test('starts idle', () {});\n    \
                 testWidgets('renders a spinner', (tester) async {});\n  \
               });\n\
             }\n",
            &mut names,
        );
        assert_eq!(
            names,
            BTreeSet::from([
                "checkout controller".to_owned(),
                "starts idle".to_owned(),
                "renders a spinner".to_owned(),
            ])
        );
    }

    #[test]
    fn dart_test_skip_true_is_not_collected_but_skip_false_is() {
        let mut names = BTreeSet::new();
        dart_test_names(
            "test('a skipped one', () {}, skip: true);\n\
             test('a not-skipped one', () {}, skip: false);\n",
            &mut names,
        );
        assert_eq!(names, BTreeSet::from(["a not-skipped one".to_owned()]));
    }

    #[test]
    fn dart_test_skip_with_a_reason_string_is_not_collected() {
        let mut names = BTreeSet::new();
        dart_test_names(
            "test('flaky on ci', () {}, skip: 'orange rail is down');\n",
            &mut names,
        );
        assert!(names.is_empty(), "{names:?}");
    }

    /// `skip:` on a *nested* call inside the body must not be mistaken for
    /// the outer test's own `skip:` argument.
    #[test]
    fn a_nested_calls_skip_argument_does_not_skip_the_outer_test() {
        let mut names = BTreeSet::new();
        dart_test_names(
            "test('still runs', () {\n  \
               configure(skip: true);\n\
             });\n",
            &mut names,
        );
        assert_eq!(names, BTreeSet::from(["still runs".to_owned()]));
    }

    /// `package:test` skips a whole group's contents when the *group*
    /// carries `skip:`. Before 2026-09-14 this reader dropped only the
    /// group's own title and still offered every `test(…)` inside it to a
    /// ✅ cell — a capability proven by a test that never runs, which is the
    /// exact failure `verify-sdk-parity` exists to refuse.
    #[test]
    fn a_skipped_group_takes_its_tests_with_it() {
        let mut names = BTreeSet::new();
        dart_test_names(
            "group('a skipped group', () {\n                 test('a test inside it', () {});\n                 testWidgets('and a widget test', (t) async {});\n             }, skip: true);\n             test('a live one outside it', () {});\n",
            &mut names,
        );
        assert_eq!(names, BTreeSet::from(["a live one outside it".to_owned()]));
    }

    #[test]
    fn a_live_group_still_yields_its_tests() {
        let mut names = BTreeSet::new();
        dart_test_names(
            "group('a live group', () {\n                 test('a test inside it', () {});\n             }, skip: false);\n",
            &mut names,
        );
        assert_eq!(
            names,
            BTreeSet::from(["a live group".to_owned(), "a test inside it".to_owned(),])
        );
    }

    /// A test somebody disabled by commenting it out is not a test, and a
    /// `test('…')` quoted inside a Dart string is data.
    #[test]
    fn commented_out_and_quoted_declarations_are_not_collected() {
        let mut names = BTreeSet::new();
        dart_test_names(
            "// test('commented out with a line comment', () {});\n             /* test('commented out with a block comment', () {}); */\n             const snippet = \"test('quoted inside a string', () {});\";\n             test('the only live one', () {});\n",
            &mut names,
        );
        assert_eq!(names, BTreeSet::from(["the only live one".to_owned()]));
    }

    /// The comment skipper must not swallow a division or a URL's `//`
    /// inside a string, which would hide every declaration after it.
    #[test]
    fn a_url_in_a_string_is_not_read_as_a_comment() {
        let mut names = BTreeSet::new();
        dart_test_names(
            "const base = 'https://api.example/v1';\n             test('still collected after a url literal', () {});\n",
            &mut names,
        );
        assert_eq!(
            names,
            BTreeSet::from(["still collected after a url literal".to_owned()])
        );
    }

    #[test]
    fn dart_raw_strings_are_read_without_escape_processing() {
        let mut names = BTreeSet::new();
        dart_test_names("test(r'a raw \\n title', () {});\n", &mut names);
        assert_eq!(names, BTreeSet::from(["a raw \\n title".to_owned()]));
    }

    #[test]
    fn dart_double_quoted_titles_and_escapes_are_read() {
        let mut names = BTreeSet::new();
        dart_test_names("test(\"a \\\"quoted\\\" title\", () {});\n", &mut names);
        assert_eq!(names, BTreeSet::from(["a \"quoted\" title".to_owned()]));
    }

    #[test]
    fn dart_a_plain_function_call_named_test_something_is_not_a_test() {
        let mut names = BTreeSet::new();
        dart_test_names(
            "testHarness('not a test framework call', () {});\nawait test('word boundary needed');\n",
            &mut names,
        );
        // `testHarness(` fails the keyword-boundary check (next char after
        // `test` is `H`, not `(`); `await test(` is a real `test(` call and
        // is collected — the leading `await` on the wrong keyword must not
        // hide the correct one.
        assert_eq!(names, BTreeSet::from(["word boundary needed".to_owned()]));
    }

    // ----------------------------------------------------------- code → doc

    /// A Rust resource module carrying every shape the enumerator must tell
    /// apart: two inherent impls (one with the impl's own lifetime
    /// parameter), a trait impl, a namespace accessor, a private helper, a
    /// nested `pub async fn`, and a doc comment quoting one.
    const RUST_RESOURCE_FIXTURE: &str = r#"//! A synthetic resource module.

pub struct WidgetsResource<'a> {
    client: &'a Client,
}

impl WidgetsResource<'_> {
    /// `POST /v1/widgets`. Do not read `pub async fn frobnicate(` here as a
    /// method: a doc comment is not a declaration, and this brace `{` must
    /// not push the depth either.
    pub async fn create(&self) -> Result<Widget, Error> {
        pub async fn helper() {}
        let path = "/v1/widgets/{id}";
        Ok(Widget)
    }

    pub async fn list(&self) -> Result<List<Widget>, Error> {
        Ok(List)
    }

    async fn sign(&self) {}

    #[must_use]
    pub fn base(&self) -> &str {
        "/v1/widgets"
    }
}

impl<'a> HolderResource<'a> {
    pub async fn retrieve(&self) -> Result<Holder, Error> {
        Ok(Holder)
    }
}

impl Debug for WidgetsResource<'_> {
    pub async fn fmt(&self) {}
}
"#;

    #[test]
    fn a_rust_resources_public_async_methods_are_enumerated_with_their_lines() {
        let mut out = Vec::new();
        rust_resource_methods(RUST_RESOURCE_FIXTURE, "sdks/rust/src/widgets.rs", &mut out);
        let found: Vec<String> = out
            .iter()
            .map(|m| format!("{}@{}", m.capability, m.line))
            .collect();
        assert_eq!(
            found,
            vec!["widgets.create@11", "widgets.list@17", "holder.retrieve@30"],
            "{found:?}"
        );
        assert!(
            out.iter().all(|m| m.file == "sdks/rust/src/widgets.rs"),
            "the file is carried through so a failure can be pasted into an editor"
        );
    }

    /// The three exclusions, stated one by one so a regression says which
    /// rule broke rather than only that the count moved.
    #[test]
    fn a_trait_impl_a_namespace_accessor_and_a_private_fn_are_not_capabilities() {
        let mut out = Vec::new();
        rust_resource_methods(RUST_RESOURCE_FIXTURE, "sdks/rust/src/widgets.rs", &mut out);
        let names: Vec<&str> = out.iter().map(|m| m.capability.as_str()).collect();
        assert!(!names.contains(&"widgets.fmt"), "a trait impl: {names:?}");
        assert!(!names.contains(&"widgets.base"), "a `pub fn`: {names:?}");
        assert!(!names.contains(&"widgets.sign"), "a private fn: {names:?}");
        assert!(
            !names.contains(&"widgets.helper") && !names.contains(&"widgets.frobnicate"),
            "a nested fn and a doc comment: {names:?}"
        );
    }

    /// A Node resource module with the members the enumerator must skip: the
    /// constructor, a `#private` method, a `private` one, and a field whose
    /// type is another resource.
    const NODE_RESOURCE_FIXTURE: &str = r#"import type { HttpClient } from "../http.js";

export class WidgetsResource {
  readonly #http: HttpClient;
  readonly sessions: HolderResource;

  constructor(http: HttpClient) {
    this.#http = http;
  }

  /** `POST /v1/widgets`. Not a declaration: `async frobnicate(` and a `{`. */
  async create(params: CreateWidgetParams): Promise<Widget> {
    const submit = async (body: string) => this.#http.post("/v1/widgets", body);
    return submit(`{"id":"${params.id}"}`);
  }

  async list(params?: ListParams): Promise<List<Widget>> {
    return this.#http.get("/v1/widgets");
  }

  async #sign(): Promise<string> {
    return "";
  }

  private async cache(): Promise<void> {}
}

export class HolderResource {
  async retrieve(): Promise<Holder> {
    return {} as Holder;
  }
}
"#;

    /// A resource whose first method's body carries every Rust literal shape
    /// that holds a brace or a quote without opening a block.
    ///
    /// `b'}'` is not invented for this fixture: `sdks/rust/src/webhooks.rs:321`
    /// has shipped `altered.push(if last == b'}' { b')' } else { b'}' });`
    /// since it was written, which is two unbalanced closing braces to a lexer
    /// that does not read character literals.
    const RUST_LITERAL_FIXTURE: &str = r##"impl WidgetsResource<'_> {
    pub async fn create(&self) -> Result<Widget, Error> {
        let mut altered = self.body();
        let last = altered.pop().unwrap_or(b'0');
        altered.push(if last == b'}' { b')' } else { b'}' });
        let _lifetime: &'static str = "{";
        let _brace = '{';
        let _raw = r#"{"id":"w_1","nested":{"a":"b"}}"#;
        Ok(Widget)
    }

    pub async fn list(&self) -> Result<List<Widget>, Error> {
        Ok(List)
    }
}
"##;

    /// A resource carrying a **nested** Rust block comment, the shape a parked
    /// method is written in.
    const RUST_NESTED_COMMENT_FIXTURE: &str = r#"impl WidgetsResource<'_> {
    /* parked while the rail is decided:
       /* the shape it had before */
       pub async fn teleport(&self) -> Result<(), Error> { Ok(()) }
    */
    pub async fn list(&self) -> Result<List<Widget>, Error> {
        Ok(List)
    }
}
"#;

    /// Rust block comments nest; TypeScript's do not.
    ///
    /// Measured 2026-09-06 before the depth count existed: the inner `*/`
    /// ended the comment, `teleport` was enumerated as shipped, and the gate
    /// **demanded a parity row for a method that does not exist** (exit 1 on
    /// this repository's own `resources.rs` with the fixture's shape pasted
    /// in). A false positive, and the cheapest way to clear one is to delete
    /// the honest comment — the exact trade `verify-status`'s own history in
    /// the xtask jobs warns about.
    #[test]
    fn a_nested_block_comment_hides_the_method_it_parked() {
        let mut out = Vec::new();
        rust_resource_methods(
            RUST_NESTED_COMMENT_FIXTURE,
            "sdks/rust/src/resources.rs",
            &mut out,
        );
        let names: Vec<&str> = out.iter().map(|m| m.capability.as_str()).collect();
        assert_eq!(
            names,
            vec!["widgets.list"],
            "a commented-out method is not shipped surface, {names:?}"
        );
    }

    /// The regression this review's decisive mutation measured on 2026-09-06.
    ///
    /// With the byte literals present and `code_only` blind to them, the
    /// `impl` body closed early, `list` was never enumerated, and the gate
    /// stayed green — silently, because the *other* SDK still backed the
    /// `widgets.list` row and the printed method count did not move. `list`
    /// is therefore the assertion that matters here: it is the method *after*
    /// the literals.
    #[test]
    fn a_character_literal_holding_a_brace_does_not_truncate_the_impl() {
        let mut out = Vec::new();
        rust_resource_methods(RUST_LITERAL_FIXTURE, "sdks/rust/src/resources.rs", &mut out);
        let found: Vec<String> = out
            .iter()
            .map(|m| format!("{}@{}", m.capability, m.line))
            .collect();
        assert_eq!(
            found,
            vec!["widgets.create@2", "widgets.list@12"],
            "every method after a brace-holding literal must still be seen, {found:?}"
        );
    }

    #[test]
    fn a_node_resource_classes_methods_are_enumerated_with_their_lines() {
        let mut out = Vec::new();
        ts_resource_methods(
            NODE_RESOURCE_FIXTURE,
            "sdks/nodejs/src/resources/widgets.ts",
            &mut out,
        );
        let found: Vec<String> = out
            .iter()
            .map(|m| format!("{}@{}", m.capability, m.line))
            .collect();
        assert_eq!(
            found,
            vec!["widgets.create@12", "widgets.list@17", "holder.retrieve@29"],
            "{found:?}"
        );
    }

    /// A generic method is still a method. Measured 2026-09-06: before the
    /// type-parameter list was skipped, `async listAll<T>()` was read as a
    /// field — the gate stayed green at `13 SDK method(s)` with an unrecorded
    /// method shipped in `sdks/nodejs`. (`13` is the enumeration of the tree
    /// that measurement was taken on; it is 14 since `refunds.retrieve`
    /// landed in `bb8de92`.) The field case is asserted alongside it, because
    /// the fix must not turn `readonly x: Y<Z>;` into a method.
    #[test]
    fn a_method_with_a_type_parameter_is_still_a_method_and_a_field_is_not() {
        assert_eq!(
            ts_method_name("  async listAll<T>(params: T): Promise<T[]> {"),
            Some("listAll".to_owned())
        );
        assert_eq!(
            ts_method_name("  expire<T extends Session>(id: string): Promise<T> {"),
            Some("expire".to_owned())
        );
        assert_eq!(ts_method_name("  readonly sessions: Resource<Http>;"), None);
        assert_eq!(ts_method_name("  readonly limit: number;"), None);
    }

    #[test]
    fn a_constructor_a_hash_private_a_private_and_a_field_are_not_capabilities() {
        let mut out = Vec::new();
        ts_resource_methods(
            NODE_RESOURCE_FIXTURE,
            "sdks/nodejs/src/resources/widgets.ts",
            &mut out,
        );
        let names: Vec<&str> = out.iter().map(|m| m.capability.as_str()).collect();
        assert!(
            !names.iter().any(|n| n.ends_with(".constructor")),
            "{names:?}"
        );
        assert!(!names.contains(&"widgets.sign"), "a #private: {names:?}");
        assert!(!names.contains(&"widgets.cache"), "a private: {names:?}");
        assert!(!names.contains(&"widgets.sessions"), "a field: {names:?}");
        assert!(!names.contains(&"widgets.submit"), "a closure: {names:?}");
    }

    /// The one alias: the type is `CheckoutSessionsResource` and every row
    /// since 2026-09-04 spells the capability the way a merchant calls it.
    #[test]
    fn the_nested_checkout_resource_keeps_the_spelling_the_rows_use() {
        let mut out = Vec::new();
        rust_resource_methods(
            "impl CheckoutSessionsResource<'_> {\n    pub async fn expire(&self) {}\n}\n",
            "sdks/rust/src/resources.rs",
            &mut out,
        );
        let names: Vec<&str> = out.iter().map(|m| m.capability.as_str()).collect();
        assert_eq!(names, vec!["checkout.sessions.expire"], "{names:?}");
    }

    #[test]
    fn a_row_opening_with_a_dotted_code_span_is_a_capability_and_nothing_else_is() {
        assert_eq!(
            row_capability("`payment_intents.create` — path, body, response object"),
            Some("payment_intents.create".to_owned())
        );
        assert_eq!(
            row_capability("`checkout.sessions.expire` — empty-bodied POST"),
            Some("checkout.sessions.expire".to_owned())
        );
        // Mid-sentence: the `checkout.session.expired` rows describe an event
        // type, not a method, and reading one as a capability would demand an
        // SDK method that must not exist.
        assert_eq!(
            row_capability("The `checkout.session.expired` event type is in this SDK's vocabulary"),
            None
        );
        assert_eq!(row_capability("`scope` sent when configured"), None);
        assert_eq!(row_capability("`User-Agent` names this SDK"), None);
        assert_eq!(row_capability("A fresh UUIDv4 `jti` per mint"), None);
    }

    /// Builds a synthetic two-SDK tree that actually **ships** two methods,
    /// with the proving tests where a real SDK keeps them: a Rust
    /// `tests/` directory and a Node `*.test.ts`, neither of which the
    /// enumerator may read as shipped surface.
    fn synthetic_sdks_shipping_widgets(label: &str) -> TempDir {
        let dir = TempDir::new(label);
        let rust_src = dir.path().join("sdks/rust/src");
        let rust_tests = dir.path().join("sdks/rust/tests");
        let node_src = dir.path().join("sdks/nodejs/src/resources");
        fs::create_dir_all(&rust_src).expect("the rust src fixture directory is creatable");
        fs::create_dir_all(&rust_tests).expect("the rust tests fixture directory is creatable");
        fs::create_dir_all(&node_src).expect("the node fixture directory is creatable");

        fs::write(
            rust_src.join("resources.rs"),
            "impl WidgetsResource<'_> {\n    \
             pub async fn create(&self) {}\n    \
             pub async fn list(&self) {}\n\
             }\n",
        )
        .expect("the rust resource fixture is writable");
        fs::write(
            rust_tests.join("widgets.rs"),
            "#[tokio::test]\n\
             async fn a_widget_is_created() {}\n\
             #[tokio::test]\n\
             async fn widgets_are_listed() {}\n\
             impl SmugglerResource<'_> {\n    \
             pub async fn smuggle(&self) {}\n\
             }\n",
        )
        .expect("the rust test fixture is writable");
        fs::write(
            node_src.join("widgets.ts"),
            "export class WidgetsResource {\n  \
             async create() {}\n  \
             async list() {}\n\
             }\n",
        )
        .expect("the node resource fixture is writable");
        fs::write(
            node_src.join("widgets.test.ts"),
            "it(\"creates a widget\", () => {});\n\
             it(\"lists widgets\", () => {});\n\
             export class StowawayResource {\n  \
             async stow() {}\n\
             }\n",
        )
        .expect("the node test fixture is writable");

        dir
    }

    const WIDGETS: &str = "| `widgets.create` | ✅ `a_widget_is_created` | ✅ `creates a widget` |\n\
                           | `widgets.list` | ✅ `widgets_are_listed` | ✅ `lists widgets` |\n";

    #[test]
    fn a_tree_whose_every_shipped_method_has_a_row_passes() {
        let dir = synthetic_sdks_shipping_widgets("parity-both-ways-pass");
        let doc = format!("{HEADER}{WIDGETS}");
        let outcome = parity_outcome(dir.path(), &doc);
        assert!(outcome.problems.is_empty(), "{:?}", outcome.problems);
        assert_eq!(outcome.methods, 2);
        assert_eq!(outcome.capability_rows, 2);
    }

    /// A resource declared in a test fixture is not shipped surface, and the
    /// tests in the same files still index — the enumerator and the test
    /// index read the same trees and must disagree about which files count.
    #[test]
    fn a_resource_declared_under_tests_is_not_enumerated_as_shipped() {
        let dir = synthetic_sdks_shipping_widgets("parity-test-only-resource");
        let doc = format!("{HEADER}{WIDGETS}");
        let outcome = parity_outcome(dir.path(), &doc);
        assert!(outcome.problems.is_empty(), "{:?}", outcome.problems);
        assert_eq!(
            outcome.methods, 2,
            "`smuggler.smuggle` and `stowaway.stow` live in test files"
        );
    }

    /// The defect this gate was extended to close, as a regression test:
    /// deleting a whole capability row was measured on 2026-09-06 to pass,
    /// 350 proving tests dropping to 347 with exit 0.
    #[test]
    fn deleting_a_whole_row_fails_and_names_the_method_it_stopped_recording() {
        let dir = synthetic_sdks_shipping_widgets("parity-deleted-row");
        let doc = format!(
            "{HEADER}| `widgets.create` | ✅ `a_widget_is_created` | ✅ `creates a widget` |\n"
        );
        let found = problems(&dir, &doc);
        assert_eq!(found.len(), 1, "{found:?}");
        let message = found.first().map(String::as_str).unwrap_or_default();
        assert!(message.contains("widgets.list"), "{message}");
        assert!(
            message.contains("sdks/rust/src/resources.rs:3"),
            "the failure names file:line, {message}"
        );
    }

    #[test]
    fn a_shipped_method_with_no_row_at_all_fails() {
        let dir = synthetic_sdks_shipping_widgets("parity-unrecorded-method");
        let doc = format!(
            "{HEADER}| A widget id is percent-encoded | ✅ `a_widget_is_created` | ✅ `creates a widget` |\n"
        );
        let found = problems(&dir, &doc);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(
            found.iter().any(|m| m.contains("widgets.create"))
                && found.iter().any(|m| m.contains("widgets.list")),
            "{found:?}"
        );
    }

    #[test]
    fn a_row_naming_a_method_no_sdk_declares_fails_and_names_the_row() {
        let dir = synthetic_sdks_shipping_widgets("parity-stale-row");
        let doc = format!(
            "{HEADER}{WIDGETS}| `widgets.teleport` | ✅ `a_widget_is_created` | ✅ `creates a widget` |\n"
        );
        let found = problems(&dir, &doc);
        assert_eq!(found.len(), 1, "{found:?}");
        let message = found.first().map(String::as_str).unwrap_or_default();
        assert!(message.contains("widgets.teleport"), "{message}");
        assert!(
            message.contains(&format!("{SDK_PARITY_DOC}:5")),
            "the failure names the row's own line, {message}"
        );
    }

    /// ADR-0015 lets a capability be written down before it exists — the
    /// `events.retrieve` row has been ⛔/⛔ since 2026-09-03 — so a row every
    /// column dates as a gap is the one that may name nothing.
    #[test]
    fn a_row_for_a_method_nothing_ships_passes_when_every_cell_is_a_dated_gap() {
        let dir = synthetic_sdks_shipping_widgets("parity-planned-gap");
        let doc = format!(
            "{HEADER}{WIDGETS}| `widgets.teleport` | ⛔ 2026-09-06 — planned. Owner: SDK maintainers | ⛔ 2026-09-06 — same. Owner: SDK maintainers |\n"
        );
        let outcome = parity_outcome(dir.path(), &doc);
        assert!(outcome.problems.is_empty(), "{:?}", outcome.problems);
        assert_eq!(outcome.gaps, 2);
    }

    /// One ✅ means something claims to ship it, which is precisely the claim
    /// the doc→code direction exists to check — so half a gap is not a gap.
    #[test]
    fn a_half_dated_row_for_a_method_nothing_ships_still_fails() {
        let dir = synthetic_sdks_shipping_widgets("parity-half-gap");
        let doc = format!(
            "{HEADER}{WIDGETS}| `widgets.teleport` | ⛔ 2026-09-06 — planned. Owner: SDK maintainers | ✅ `creates a widget` |\n"
        );
        let found = problems(&dir, &doc);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found
                .first()
                .is_some_and(|m| m.contains("names a method no SDK declares")),
            "{found:?}"
        );
    }

    /// **The escape this gate shipped with until 2026-09-08**, as a
    /// regression test. Deleting a method from ONE SDK left
    /// `verify-sdk-parity` green: the doc→code direction was satisfied while
    /// the *other* column still declared it, and the ✅ cell's named test is
    /// source text that goes on existing because it belongs to that other
    /// SDK. Measured on `sdks/rust`'s `invoices.void`, exit 0.
    ///
    /// The fixture removes `list` from the Rust tree only, and both cells of
    /// the `widgets.list` row keep naming tests that really exist — which is
    /// exactly the shape that used to pass.
    #[test]
    fn a_tick_for_a_method_only_the_other_sdk_declares_fails() {
        let dir = synthetic_sdks_shipping_widgets("parity-one-sided-method");
        fs::write(
            dir.path().join("sdks/rust/src/resources.rs"),
            "impl WidgetsResource<'_> {\n    pub async fn create(&self) {}\n}\n",
        )
        .expect("the rust resource fixture is rewritable");

        let doc = format!("{HEADER}{WIDGETS}");
        let found = problems(&dir, &doc);
        assert_eq!(found.len(), 1, "{found:?}");
        let message = found.first().map(String::as_str).unwrap_or_default();
        assert!(message.contains("widgets.list"), "{message}");
        assert!(message.contains("sdks/rust"), "{message}");
        assert!(
            !message.contains("sdks/nodejs"),
            "the SDK that still ships it is not the one at fault, {message}"
        );
    }

    /// The other half of the same rule: a ⛔ cell is how a column that does
    /// not declare the method answers, and it still passes.
    #[test]
    fn a_dated_gap_is_how_the_sdk_that_lacks_the_method_answers() {
        let dir = synthetic_sdks_shipping_widgets("parity-one-sided-gap");
        fs::write(
            dir.path().join("sdks/rust/src/resources.rs"),
            "impl WidgetsResource<'_> {\n    pub async fn create(&self) {}\n}\n",
        )
        .expect("the rust resource fixture is rewritable");

        let doc = format!(
            "{HEADER}| `widgets.create` | ✅ `a_widget_is_created` | ✅ `creates a widget` |\n\
             | `widgets.list` | ⛔ 2026-09-08 — not built here. Owner: SDK maintainers | ✅ `lists widgets` |\n"
        );
        let outcome = parity_outcome(dir.path(), &doc);
        assert!(outcome.problems.is_empty(), "{:?}", outcome.problems);
        assert_eq!(outcome.gaps, 1);
    }

    /// A row that names no `<resource>.<method>` states a behaviour spanning
    /// methods, and the per-column rule must not invent a method for it —
    /// most of the matrix's rows are that shape.
    #[test]
    fn a_behaviour_row_is_untouched_by_the_per_column_rule() {
        let dir = synthetic_sdks_shipping_widgets("parity-behaviour-row");
        let doc = format!(
            "{HEADER}{WIDGETS}| A widget id is percent-encoded | ✅ `a_widget_is_created` | ✅ `creates a widget` |\n"
        );
        let outcome = parity_outcome(dir.path(), &doc);
        assert!(outcome.problems.is_empty(), "{:?}", outcome.problems);
    }

    /// [`PARITY_COLUMN_SPELLINGS`], both ways, on a synthetic tree that
    /// declares the real entry's spelling: the camelCase declaration answers
    /// the snake_case row, and the entry is then not stale.
    #[test]
    fn a_column_may_spell_a_capability_its_own_way_when_the_table_says_so() {
        let dir = TempDir::new("parity-spelling");
        let rust_src = dir.path().join("sdks/rust/src");
        let rust_tests = dir.path().join("sdks/rust/tests");
        let node_src = dir.path().join("sdks/nodejs/src/resources");
        for path in [&rust_src, &rust_tests, &node_src] {
            fs::create_dir_all(path).expect("the fixture directory is creatable");
        }
        fs::write(
            rust_src.join("resources.rs"),
            "impl InvoicesResource<'_> {\n    pub async fn mark_uncollectible(&self) {}\n}\n",
        )
        .expect("the rust fixture is writable");
        fs::write(
            rust_tests.join("invoices.rs"),
            "#[tokio::test]\nasync fn a_write_off() {}\n",
        )
        .expect("the rust test fixture is writable");
        fs::write(
            node_src.join("invoices.ts"),
            "export class InvoicesResource {\n  async markUncollectible() {}\n}\n",
        )
        .expect("the node fixture is writable");
        fs::write(
            node_src.join("invoices.test.ts"),
            "it(\"writes one off\", () => {});\n",
        )
        .expect("the node test fixture is writable");

        let doc = format!(
            "{HEADER}| `invoices.mark_uncollectible` | ✅ `a_write_off` | ✅ `writes one off` |\n"
        );
        let outcome = parity_outcome(dir.path(), &doc);
        assert!(outcome.problems.is_empty(), "{:?}", outcome.problems);
        assert_eq!(
            outcome.methods, 1,
            "the two spellings are ONE capability, not two"
        );

        // And the stale direction: spell it snake_case in the Node tree too,
        // so the entry exempts nothing, and the table itself is the failure.
        fs::write(
            node_src.join("invoices.ts"),
            "export class InvoicesResource {\n  async mark_uncollectible() {}\n}\n",
        )
        .expect("the node fixture is rewritable");
        let found = problems(&dir, &doc);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found.first().is_some_and(
                |m| m.contains("PARITY_COLUMN_SPELLINGS") && m.contains("exempts nothing")
            ),
            "{found:?}"
        );
    }

    /// The vacuity guard. Both new directions are satisfied by an enumerator
    /// that finds nothing, so the count this repository's own SDKs yield is
    /// asserted rather than merely printed — and asserted by name, because a
    /// bare count would survive the list changing under it.
    ///
    /// **That is not hypothetical: it happened during this branch's rebase.**
    /// Written against a tree with 13 methods, this test failed on
    /// 2026-09-06 when the branch was rebased onto `bb8de92`, which merged
    /// issue #45 and added `refunds.retrieve` to *both* SDKs. Git reported no
    /// conflict — #45 touched the SDK sources and the matrix, this branch
    /// touched the gate — so a count-only guard would have stayed green while
    /// silently widening what "enumerated everything" means. The by-name
    /// assertion named the SDK (`sdks/rust`) and printed both lists.
    ///
    /// It asserts **two** different things, and a reader hitting the failure
    /// needs to know which one broke, because only one of them is a defect:
    ///
    /// 1. neither enumerator has gone quiet (the vacuity half), and
    /// 2. the two SDKs happen to declare the *same* 32 methods today.
    ///
    /// (2) is a fact about this tree, **not** a rule — ADR-0015 decision 2
    /// expressly lets a capability land in one SDK with a dated ⛔ row for the
    /// other, and the day that happens this test fails while nothing is wrong.
    /// The list is still asserted rather than relaxed to "non-empty", because
    /// a guard that only counts is a guard that survives the list changing
    /// under it; the message below is what carries the distinction.
    ///
    /// The comparison is over **canonical** capability names, so the one
    /// entry in [`PARITY_COLUMN_SPELLINGS`] does not read as a divergence
    /// here; the raw spellings are pinned separately below, because a table
    /// entry nobody can see the effect of is one nobody maintains.
    ///
    /// **It caught exactly that on 2026-09-08**, one branch later: exp33's
    /// thirteen invoice methods landed in both SDKs and this list was not
    /// updated with them, so `cargo nextest -p xtask` failed on a head whose
    /// `cargo xtask verify` was green — `verify-sdk-parity` counts capabilities, and
    /// only this test names them. The list is the thirteen longer for it.
    #[test]
    fn the_repositorys_own_sdks_enumerate_exactly_the_capabilities_the_matrix_records() {
        /// What to do about a failure, since two unlike causes reach it.
        const WHEN_THIS_FAILS: &str = "\nIf an enumerator went quiet (an empty or short list), that \
             is the defect this guard exists for: both new parity directions pass vacuously when \
             nothing is enumerated. If instead a capability was deliberately added to one SDK \
             only, nothing is broken — ADR-0015 allows it with a dated ⛔ row — and this list is \
             what you update, in the same commit as the row.";
        let root = repo_root();
        let expected = [
            "account_holders.retrieve",
            "balance.retrieve",
            "checkout.sessions.create",
            "checkout.sessions.expire",
            "checkout.sessions.list",
            "checkout.sessions.retrieve",
            // S4a, 2026-09-06. Five methods, both SDKs, in one PR — so this
            // list moves for the ordinary reason rather than the alarming
            // one: a capability landed in both columns, not an enumerator
            // going quiet.
            "customers.create",
            "customers.del",
            "customers.list",
            "customers.retrieve",
            "customers.update",
            "events.list",
            // S4b, 2026-09-08 (exp33). Thirteen methods, both SDKs, in one
            // PR — the ordinary reason again. `invoice_items` has no `list`:
            // the server mounts no collection GET and a line is read off its
            // invoice.
            "invoice_items.create",
            "invoice_items.del",
            "invoice_items.retrieve",
            "invoice_items.update",
            "invoices.create",
            "invoices.del",
            "invoices.finalize",
            "invoices.list",
            "invoices.mark_uncollectible",
            "invoices.pay",
            "invoices.retrieve",
            "invoices.update",
            "invoices.void",
            "payment_intents.cancel",
            "payment_intents.confirm",
            "payment_intents.create",
            "payment_intents.list",
            "payment_intents.retrieve",
            // Wave 3 of RFC-0003, 2026-09-16. Three methods, both SDKs, in one
            // PR: `refunds.update`, `refunds.list` and `refunds.cancel` landed
            // beside the routes they call. So this list moves for the ordinary
            // reason — a capability landed in both columns — and not for the
            // alarming one, an enumerator going quiet.
            "refunds.cancel",
            "refunds.create",
            "refunds.list",
            "refunds.retrieve",
            "refunds.update",
        ];
        for column in ["sdks/rust", "sdks/nodejs"] {
            let raw: BTreeSet<String> = sdk_methods(&root, column)
                .into_iter()
                .map(|m| m.capability)
                .collect();
            assert!(
                !raw.is_empty(),
                "{column} enumerated NOTHING, which passes both new parity directions \
                 vacuously{WHEN_THIS_FAILS}"
            );
            let canonical: BTreeSet<String> = raw
                .iter()
                .map(|c| {
                    canonical_capability(column, c)
                        .map_or_else(|| c.clone(), |(_, name)| name.to_owned())
                })
                .collect();
            let found: Vec<&str> = canonical.iter().map(String::as_str).collect();
            assert_eq!(found, expected, "{column}{WHEN_THIS_FAILS}");
        }

        // The one capability the two SDKs spell differently, pinned by name in
        // BOTH directions. Without this, `PARITY_COLUMN_SPELLINGS` could be
        // deleted and the canonical comparison above would still pass — the
        // Rust spelling is the canonical one, so only the Node column would
        // notice, and only through the gate's own stale-entry rule.
        let node: BTreeSet<String> = sdk_methods(&root, "sdks/nodejs")
            .into_iter()
            .map(|m| m.capability)
            .collect();
        assert!(
            node.contains("invoices.markUncollectible")
                && !node.contains("invoices.mark_uncollectible"),
            "sdks/nodejs spells it Stripe's way (2026-09-08); sdks/rust cannot, and \
             PARITY_COLUMN_SPELLINGS is what makes the one row cover both{WHEN_THIS_FAILS}"
        );
        let rust: BTreeSet<String> = sdk_methods(&root, "sdks/rust")
            .into_iter()
            .map(|m| m.capability)
            .collect();
        assert!(
            rust.contains("invoices.mark_uncollectible")
                && !rust.contains("invoices.markUncollectible"),
            "sdks/rust spells it snake_case, which is the row's spelling{WHEN_THIS_FAILS}"
        );
    }

    /// The folder split must not hide a table: count the tables and rows in
    /// every file of `schemas/sdk-parity/` with a plain line scan that shares
    /// no code with [`parity_tables`], and require the reader to find the
    /// same. A file the reader skipped, or a table it stopped reading early,
    /// makes the two counts differ.
    #[test]
    fn every_table_and_row_in_the_folder_is_read() {
        let files = read_data_folder(&repo_root(), SDK_PARITY_DIR).expect("the folder is readable");
        let (mut want_tables, mut want_rows) = (0usize, 0usize);
        for (_, text) in &files {
            if text.lines().any(|l| l.starts_with("| Capability |")) {
                want_tables += text
                    .lines()
                    .filter(|l| l.starts_with("| Capability |"))
                    .count();
                want_rows += text.lines().filter(|l| l.starts_with("| ")).count()
                    - 2 * text
                        .lines()
                        .filter(|l| l.starts_with("| Capability |"))
                        .count();
            }
        }
        let tables: Vec<ParityTable> = files
            .iter()
            .flat_map(|(file, text)| parity_tables(file, text))
            .collect();
        let rows: usize = tables.iter().map(|t| t.rows.len()).sum();
        assert!(
            want_tables > 10,
            "the scan found only {want_tables} table(s)"
        );
        assert_eq!(tables.len(), want_tables, "tables the reader missed");
        assert_eq!(rows, want_rows, "rows the reader missed");
        let seen: BTreeSet<&str> = tables.iter().map(|t| t.file.as_str()).collect();
        assert!(
            seen.len() > 1,
            "the tables must come from many files, not one: {seen:?}"
        );
    }

    /// A bad cell in the second file fails the gate and names that file; the
    /// same folder without it passes. Proves a file after the first is read.
    #[test]
    fn a_table_in_a_later_file_of_the_folder_is_checked() {
        let dir = TempDir::new("parity-folder");
        let test_dir = dir.path().join("sdks/flutter-fixture/test");
        fs::create_dir_all(&test_dir).expect("the fixture directory is creatable");
        fs::write(
            test_dir.join("a_test.dart"),
            "void main() {\n  test('starts idle', () {});\n}\n",
        )
        .expect("the fixture is writable");
        let folder = dir.path().join(SDK_PARITY_DIR);
        fs::create_dir_all(&folder).expect("the folder is creatable");
        let table = |cell: &str| {
            format!("| Capability | `sdks/flutter-fixture` |\n| --- | --- |\n| a row | {cell} |\n")
        };
        fs::write(folder.join("a.md"), table("✅ `starts idle`")).expect("a.md is writable");
        fs::write(folder.join("index.md"), "# no table here\n").expect("index.md is writable");
        assert_eq!(verify_sdk_parity(dir.path()), Ok(()));

        fs::write(folder.join("b.md"), table("✅ `no such test`")).expect("b.md is writable");
        let error = verify_sdk_parity(dir.path()).expect_err("b.md names a missing test");
        assert!(
            error.contains(&format!("{SDK_PARITY_DIR}/b.md:3")),
            "the failure names the second file and its line: {error}"
        );

        fs::remove_dir_all(&folder).expect("the folder is removable");
        fs::create_dir_all(&folder).expect("the folder is creatable");
        let error = verify_sdk_parity(dir.path()).expect_err("an empty folder reads nothing");
        assert!(error.contains("no Markdown file"), "{error}");
    }

    #[test]
    fn the_repositorys_own_matrix_passes() {
        let root = repo_root();
        let files = read_data_folder(&root, SDK_PARITY_DIR).expect("the matrix is readable");
        let outcome = parity_outcome_in(&root, &files);
        assert!(outcome.problems.is_empty(), "{:#?}", outcome.problems);
        assert!(
            outcome.proven > 50,
            "the matrix should name many tests, named {}",
            outcome.proven
        );
    }
}

#[cfg(test)]
mod link_tests {
    use super::*;
    use crate::signing_key_tests::TempDir;

    /// A throwaway git repository holding `files`, all staged.
    ///
    /// Staged rather than committed: `git ls-files` reads the index, so this
    /// needs no `user.email` and no commit, and the tests drive the real
    /// [`tracked_paths`] rather than a stand-in for it — which is the point,
    /// because "tracked" is the rule the gate turns on.
    fn repo_with(files: &[(&str, &str)]) -> TempDir {
        let dir = TempDir::new("verify-links");
        write_all(dir.path(), files);
        git(dir.path(), &["init", "-q"]);
        git(dir.path(), &["add", "-A"]);
        dir
    }

    fn write_all(root: &Path, files: &[(&str, &str)]) {
        for (path, contents) in files {
            let full = root.join(path);
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent).expect("the parent directory is creatable");
            }
            fs::write(&full, contents).expect("the file is writable");
        }
    }

    fn git(root: &Path, args: &[&str]) {
        let status = std::process::Command::new("git")
            .args(args)
            .current_dir(root)
            .status()
            .expect("git is on PATH — verify-links needs it too");
        assert!(status.success(), "git {args:?} failed");
    }

    /// The decisive negative: one wrong path, and the gate fails naming the
    /// file, the line, what was written and what it resolved to.
    #[test]
    fn one_broken_relative_link_fails_the_gate() {
        let repo = repo_with(&[("docs/a.md", "See [b](b.md).\n")]);
        let error = verify_links(repo.path()).expect_err("b.md is not tracked");
        assert!(
            error.contains("docs/a.md:1: b.md -> docs/b.md"),
            "the message must locate the link and show the resolution: {error}"
        );
    }

    /// The other half of the pair: the same document passes once the file it
    /// names exists, so the failure above is about the target and not about
    /// the parser refusing every link.
    #[test]
    fn the_same_link_passes_once_its_target_is_tracked() {
        let repo = repo_with(&[("docs/a.md", "See [b](b.md).\n"), ("docs/b.md", "# B\n")]);
        assert!(verify_links(repo.path()).is_ok());
    }

    /// A file that exists on this machine and nowhere else does not satisfy a
    /// link. This is what `git ls-files` buys over a directory walk, and it
    /// is the rule that keeps a green run meaningful on a fresh clone.
    #[test]
    fn a_file_that_is_present_but_untracked_does_not_satisfy_a_link() {
        let repo = repo_with(&[("docs/a.md", "See [b](b.md).\n")]);
        write_all(repo.path(), &[("docs/b.md", "# B, never staged\n")]);
        let error = verify_links(repo.path()).expect_err("b.md is on disk but untracked");
        assert!(error.contains("docs/a.md:1: b.md -> docs/b.md"), "{error}");
    }

    #[test]
    fn a_link_inside_a_fenced_block_is_not_a_link() {
        let repo = repo_with(&[(
            "docs/a.md",
            "Prose.\n\n```text\n[gone](gone.md)\n```\n\nMore prose.\n",
        )]);
        assert!(verify_links(repo.path()).is_ok());
    }

    /// A fence's info string may not itself contain a backtick — the clause
    /// that keeps ```` ```` ```ignore ```` ```` (a four-backtick code span, and
    /// how `docs/status.md` line 69 is written) from opening a block that
    /// never closes. Delete it from [`fence_marker`] and this test passes
    /// vacuously while 2 200 of `docs/status.md`'s lines stop being checked.
    #[test]
    fn a_backtick_run_whose_info_string_holds_backticks_opens_no_fence() {
        // Line 1 is `docs/status.md`'s line 69, shape for shape: a
        // four-backtick code span, at the start of a line, whose content is a
        // three-backtick fence.
        let repo = repo_with(&[(
            "docs/a.md",
            "```` ```ignore ```` doctest fences are reported.\n\nSee [gone](gone.md).\n",
        )]);
        let error = verify_links(repo.path()).expect_err("the link after the code span is checked");
        assert!(
            error.contains("docs/a.md:3: gone.md -> docs/gone.md"),
            "{error}"
        );
    }

    /// A closing fence carries no info string, so an inner ```` ```rust ````
    /// does not end the block three lines early and expose code as prose.
    #[test]
    fn an_inner_fence_with_an_info_string_does_not_close_the_block() {
        let repo = repo_with(&[(
            "docs/a.md",
            "````markdown\n```rust\n[gone](gone.md)\n```\n````\n",
        )]);
        assert!(verify_links(repo.path()).is_ok());
    }

    #[test]
    fn a_link_inside_a_code_span_or_an_html_comment_is_not_a_link() {
        let repo = repo_with(&[(
            "docs/a.md",
            "Write it `[gone](gone.md)` like this.\n\n<!-- [also-gone](also-gone.md) -->\n",
        )]);
        assert!(verify_links(repo.path()).is_ok());
    }

    /// An unterminated `<!--` is left as ordinary text rather than masking
    /// the rest of the file: a masker that deletes too much makes this gate
    /// pass by finding nothing.
    #[test]
    fn an_unterminated_html_comment_does_not_swallow_the_document() {
        let repo = repo_with(&[(
            "docs/a.md",
            "<!-- opened and never closed\n\n[gone](gone.md)\n",
        )]);
        assert!(verify_links(repo.path()).is_err());
    }

    #[test]
    fn a_fragment_and_a_line_suffix_resolve_to_the_file_itself() {
        let repo = repo_with(&[
            (
                "docs/a.md",
                "[h](b.md#a-heading) and [src](../src/lib.rs:42) and [col](../src/lib.rs:42:7)\n",
            ),
            ("docs/b.md", "# A heading\n"),
            ("src/lib.rs", "fn main() {}\n"),
        ]);
        assert!(verify_links(repo.path()).is_ok());
    }

    /// The fragment is stripped, never resolved — so a *file* that is gone is
    /// still reported, with the target shown as the author wrote it.
    #[test]
    fn a_fragment_does_not_excuse_a_missing_file() {
        let repo = repo_with(&[("docs/a.md", "[h](gone.md#a-heading)\n")]);
        let error = verify_links(repo.path()).expect_err("gone.md is not tracked");
        assert!(
            error.contains("docs/a.md:1: gone.md#a-heading -> docs/gone.md"),
            "{error}"
        );
    }

    #[test]
    fn a_reference_definition_is_checked() {
        let repo = repo_with(&[(
            "docs/a.md",
            "See [the flow][flow].\n\n[flow]: gone.md \"A title\"\n",
        )]);
        let error = verify_links(repo.path()).expect_err("the definition names a missing file");
        assert!(
            error.contains("docs/a.md:3: gone.md -> docs/gone.md"),
            "{error}"
        );
    }

    #[test]
    fn an_angle_bracketed_target_with_spaces_parses() {
        let repo = repo_with(&[
            ("docs/a.md", "[x](<a file.md>) and [y](<gone file.md>)\n"),
            ("docs/a file.md", "# Spaces\n"),
        ]);
        let error = verify_links(repo.path()).expect_err("the second target is missing");
        assert!(
            error.contains("docs/a.md:1: gone file.md -> docs/gone file.md"),
            "{error}"
        );
        assert!(
            !error.contains("docs/a file.md"),
            "the first target resolves: {error}"
        );
    }

    #[test]
    fn an_image_target_is_checked_like_any_other() {
        let repo = repo_with(&[("docs/a.md", "![a diagram](diagram.svg)\n")]);
        assert!(verify_links(repo.path()).is_err());
    }

    #[test]
    fn a_link_to_a_directory_that_holds_a_tracked_file_resolves() {
        let repo = repo_with(&[
            ("docs/a.md", "See [the runbooks](../docs/runbooks).\n"),
            ("docs/runbooks/one.md", "# One\n"),
        ]);
        assert!(verify_links(repo.path()).is_ok());
    }

    #[test]
    fn a_target_that_climbs_above_the_repository_root_is_reported() {
        let repo = repo_with(&[("docs/a.md", "[out](../../elsewhere.md)\n")]);
        let error = verify_links(repo.path()).expect_err("the target leaves the repository");
        assert!(error.contains("escapes the repository root"), "{error}");
    }

    #[test]
    fn http_mailto_and_bare_anchor_targets_are_skipped() {
        let repo = repo_with(&[(
            "docs/a.md",
            "[a](https://example.invalid/x) [b](HTTP://EXAMPLE.INVALID) \
             [c](mailto:nobody@example.invalid) [d](#a-heading)\n",
        )]);
        assert!(verify_links(repo.path()).is_ok());
    }

    #[test]
    fn a_percent_escaped_target_is_decoded_before_it_is_resolved() {
        let repo = repo_with(&[
            ("docs/a.md", "[x](a%20file.md)\n"),
            ("docs/a file.md", "# Spaces\n"),
        ]);
        assert!(verify_links(repo.path()).is_ok());
    }

    // ---- the parser, driven directly ------------------------------------

    #[test]
    fn a_stray_close_bracket_and_paren_in_prose_is_not_a_link() {
        assert!(doc_links("the closing ]( of a thing\n").is_empty());
    }

    #[test]
    fn a_destination_may_carry_balanced_parentheses_and_a_title() {
        assert_eq!(
            doc_links("[x](docs/a(b).md \"why\")\n"),
            vec![DocLink {
                line: 1,
                target: "docs/a(b).md".to_owned()
            }]
        );
    }

    /// Link *text* may wrap; the line reported is the destination's, which is
    /// the line an author has to edit.
    #[test]
    fn link_text_may_wrap_across_lines() {
        assert_eq!(
            doc_links("see [the long\ntext](docs/a.md)\n"),
            vec![DocLink {
                line: 2,
                target: "docs/a.md".to_owned()
            }]
        );
    }

    /// A destination may not contain a newline, so an unclosed `(` gives up
    /// instead of consuming the paragraph.
    #[test]
    fn a_destination_containing_a_newline_is_not_a_link() {
        assert!(doc_links("[x](docs/\na.md)\n").is_empty());
    }

    #[test]
    fn a_line_suffix_is_stripped_only_when_it_is_digits() {
        assert_eq!(strip_line_suffix("src/lib.rs:42"), "src/lib.rs");
        assert_eq!(strip_line_suffix("src/lib.rs:42:7"), "src/lib.rs");
        assert_eq!(strip_line_suffix("docs/a:b.md"), "docs/a:b.md");
    }

    /// A link to the repository root is a link, not a broken one. It folds
    /// to no path segments at all, which is neither a tracked file nor an
    /// ancestor of one until [`ancestor_directories`] says the root counts —
    /// delete that line and this fails.
    #[test]
    fn a_link_to_the_repository_root_resolves() {
        let repo = repo_with(&[("docs/a.md", "See [the repository](../).\n")]);
        assert!(
            verify_links(repo.path()).is_ok(),
            "the root is a directory this repository has"
        );
    }

    #[test]
    fn a_root_relative_target_resolves_from_the_repository_root() {
        assert_eq!(
            resolve_against("docs/plans/a.md", "/docs/status.md").as_deref(),
            Some("docs/status.md")
        );
        assert_eq!(
            resolve_against("docs/plans/a.md", "../status.md").as_deref(),
            Some("docs/status.md")
        );
        assert_eq!(resolve_against("a.md", "../../x.md"), None);
    }
}

#[cfg(test)]
mod citation_tests {
    use super::*;

    /// The aliases the extraction is given in these tests. The live name is
    /// asked of `gh` in production; here it is fixed so the patterns can be
    /// proven with no network at all.
    fn aliases() -> Vec<String> {
        REPOSITORY_ALIASES.iter().map(|a| (*a).to_owned()).collect()
    }

    fn kinds_and_ids(text: &str) -> Vec<(CitationKind, String)> {
        citations_in(text, &aliases())
            .into_iter()
            .map(|c| (c.kind, c.id))
            .collect()
    }

    /// The reason the rule is "eleven digits" rather than "the word `run`
    /// followed by digits": this repository writes runs in lists, and a
    /// cue-word rule checks the first and ignores the three places a wrong id
    /// would actually hide.
    #[test]
    fn every_run_id_in_a_list_is_a_citation_not_just_the_first() {
        assert_eq!(
            run_id_citations(
                "Runs `33772512791`, `33784613048`, `33789060270` and `33792230539` are green."
            ),
            vec!["33772512791", "33784613048", "33789060270", "33792230539"]
        );
    }

    #[test]
    fn digits_attached_to_something_else_are_not_a_run_id() {
        // An image tag, a URL path (answered for by the URL rule, which knows
        // *whose* run it is), a twelve-digit number, and a dotted one.
        assert!(run_id_citations("pushed as `:sha-33929374661`").is_empty());
        assert!(
            run_id_citations("https://github.com/marcjazz/authkestra/actions/runs/33929374661")
                .is_empty()
        );
        assert!(run_id_citations("the number 339293746612").is_empty());
        assert!(run_id_citations("version 1.33929374661").is_empty());
    }

    #[test]
    fn a_pull_request_cue_and_an_issue_cue_choose_different_endpoints() {
        assert_eq!(
            kinds_and_ids("Delivered in PR #15 and tracked by Issue #11.\n"),
            vec![
                (CitationKind::Pull, "15".to_owned()),
                (CitationKind::Issue, "11".to_owned()),
            ]
        );
        assert_eq!(
            CitationKind::Pull.api_path("15"),
            "repos/{owner}/{repo}/pulls/15"
        );
        assert_eq!(
            CitationKind::Issue.api_path("11"),
            "repos/{owner}/{repo}/issues/11"
        );
        assert_eq!(
            CitationKind::Run.api_path("33929374661"),
            "repos/{owner}/{repo}/actions/runs/33929374661"
        );
    }

    /// One cue can carry a list. All three separators this tree actually
    /// uses.
    #[test]
    fn a_second_number_continues_the_first_citations_cue() {
        assert_eq!(
            hash_citations("Steps 2–3, PRs #16–#17"),
            vec![
                (CitationKind::Pull, "16".to_owned()),
                (CitationKind::Pull, "17".to_owned())
            ]
        );
        assert_eq!(
            hash_citations("an audit and a CI timeout fix (PRs #23, #24)"),
            vec![
                (CitationKind::Pull, "23".to_owned()),
                (CitationKind::Pull, "24".to_owned())
            ]
        );
        assert_eq!(
            hash_citations("(Steps 0–8 merged, PR #27 and #28)"),
            vec![
                (CitationKind::Pull, "27".to_owned()),
                (CitationKind::Pull, "28".to_owned())
            ]
        );
    }

    /// A cue must not bleed down the line past a word: the second number here
    /// is an example payload in a runbook, not a pull request.
    #[test]
    fn a_cue_does_not_carry_past_intervening_prose() {
        assert_eq!(
            hash_citations("Delivered in PR #20 — then `-d \"description=Order #1234\"`"),
            vec![(CitationKind::Pull, "20".to_owned())]
        );
    }

    /// Every uncued `#n` this tree actually contains, and why none of them is
    /// a citation. If the cue rule is ever loosened, this is the test that
    /// fails first.
    #[test]
    fn an_uncued_hash_number_is_not_a_citation() {
        for line in [
            // Runbook example payloads.
            "        description: \"Order #42 (rush)\"",
            "  -d \"description=Order #1234\"",
            // Commit ordinals, not pull requests.
            "`237c716` (#1, CLI/env config) → `9e92d02` (#2, kebab-case rename)",
            "**Status.** In progress. Commit `#7`",
            // A numbered question in ADR-0009.
            "`AGENTS.md` open question #4 records, as of that writing:",
        ] {
            assert!(
                hash_citations(line).is_empty(),
                "must not be read as a citation: {line}"
            );
        }
    }

    #[test]
    fn a_hash_attached_to_a_word_is_a_cross_repository_reference_or_not_a_number_at_all() {
        // Someone else's tracker, and a cryptography standard.
        assert!(hash_citations("RFC 9449 DPoP replay tracking, authkestra#291").is_empty());
        assert!(hash_citations("a PEM RSA private key (PKCS#8 or PKCS#1)").is_empty());
    }

    #[test]
    fn a_markdown_heading_and_an_anchor_link_are_not_citations() {
        assert!(hash_citations("### 9 the known flake").is_empty());
        assert!(hash_citations("#9 would be a heading if it were one").is_empty());
        assert!(hash_citations("Was [§9](#9-the-known-flake-a-real-defect)").is_empty());
    }

    #[test]
    fn the_two_word_pull_request_cue_is_recognised() {
        assert_eq!(
            hash_citations("the first green `ci` on this fix's own pull request (#14)"),
            vec![(CitationKind::Pull, "14".to_owned())]
        );
    }

    #[test]
    fn a_url_is_a_citation_only_when_it_names_this_repository() {
        assert_eq!(
            repository_url_citations("https://github.com/vaam-apps/vpay/issues/11", &aliases()),
            vec![(CitationKind::Issue, "11".to_owned())]
        );
        assert_eq!(
            repository_url_citations("https://github.com/vaam-store/vpay/pull/24", &aliases()),
            vec![(CitationKind::Pull, "24".to_owned())]
        );
        assert_eq!(
            repository_url_citations(
                "https://github.com/vymalo/vpay/actions/runs/33929374661",
                &aliases()
            ),
            vec![(CitationKind::Run, "33929374661".to_owned())]
        );
        // Somebody else's repository. Resolving it here asks GitHub the wrong
        // question, and a wrong question with a confident answer is worse
        // than no check.
        assert!(
            repository_url_citations(
                "https://github.com/marcjazz/authkestra/issues/185",
                &aliases()
            )
            .is_empty()
        );
    }

    /// Unlike [`doc_links`], a citation inside a fence or a code span still
    /// counts: the runbooks cite evidence by pasting the command that
    /// produces it, and the ids are almost always inside backticks.
    #[test]
    fn a_citation_inside_a_code_fence_is_still_a_claim() {
        let text = "```console\n$ gh run view 33929374661\n```\n";
        assert_eq!(
            kinds_and_ids(text),
            vec![(CitationKind::Run, "33929374661".to_owned())]
        );
    }

    #[test]
    fn a_citation_carries_the_line_it_was_written_on() {
        let text = "first line\n\nDelivered in PR #15.\n";
        assert_eq!(
            citations_in(text, &aliases()),
            vec![Citation {
                kind: CitationKind::Pull,
                id: "15".to_owned(),
                line: 3,
            }]
        );
    }

    /// The decisive negative for the property this command's own doc comment
    /// puts first: **it fails rather than skips when `gh` is missing**. Until
    /// 2026-09-05 that was prose with no guard — every other test here is a
    /// pattern test, so replacing the `?` in `verify_citations_via` with
    /// `println!("skipped"); return Ok(())` passed the whole suite. It does
    /// not now.
    #[test]
    fn a_missing_gh_fails_the_gate_rather_than_skipping() {
        let error = verify_citations_via(&repo_root(), "gh-that-is-not-installed")
            .expect_err("a citation nothing resolved is a citation nothing checked");
        assert!(
            error.contains("needs the GitHub CLI and cannot run without it"),
            "the failure must name the missing dependency: {error}"
        );
    }

    /// The other half of never-skipping: a rate limit is an outage, not a
    /// finding. A 404 is the finding this gate reports; a 403 or 429 has to
    /// stop the run, because reporting the rest of the batch as missing sends
    /// somebody to delete claims that are true.
    #[test]
    fn a_refused_request_stops_the_run_rather_than_reporting_a_missing_id() {
        assert_eq!(classify_gh_status("p", 200), Ok(200));
        assert_eq!(classify_gh_status("p", 404), Ok(404));
        for refused in [403u16, 429] {
            let error = classify_gh_status("p", refused).expect_err("an outage is not a finding");
            assert!(error.contains("Nothing was concluded"), "{error}");
        }
        assert!(classify_gh_status("p", 500).is_err());
    }

    /// A GitHub run id is a decimal integer and is never zero-padded, so an
    /// eleven-digit number that starts with `0` is something else. This tree
    /// writes exactly that: `01753401600` is a webhook timestamp in
    /// `sdks/rust/src/webhooks.rs` and `01700000100` in
    /// `sdks/nodejs/src/webhooks.test.ts`. Neither is in Markdown today; the
    /// `t=1753401600` in `docs/flows/webhooks.md:5` is one paste away.
    #[test]
    fn a_zero_padded_eleven_digit_number_is_not_a_run_id() {
        assert!(run_id_citations("`t=01753401600,v1=<hex hmac>`").is_empty());
        assert!(run_id_citations("the timestamp 01700000100 is padded").is_empty());
        assert_eq!(run_id_citations("run 33929374661"), vec!["33929374661"]);
    }

    /// The escape hatch is five named pairs of two ids, not a marker anyone
    /// can write. Three are mutation records: a document that reports
    /// "substituting `39999999999` leaves every gate green" has to be able to
    /// print the id in order to say so. Two are MTN's sandbox test MSISDN in
    /// the runbook that tells an operator to type it and the verification
    /// page that records typing it. An exemption for any other id, or for a
    /// document that is not one of those, fails here and has to argue for
    /// itself in review.
    #[test]
    fn every_exempt_id_is_an_invented_run_or_the_sandbox_msisdn() {
        assert_eq!(CITATIONS_THAT_ARE_NOT_CLAIMS.len(), 5);
        for (file, id) in CITATIONS_THAT_ARE_NOT_CLAIMS {
            match id {
                "39999999999" => assert!(
                    file.starts_with("docs/plans/step9-notes/release-claims")
                        || file == "docs/plans/exp6-notes/opus.md",
                    "an exemption outside the mutation records needs its own reasoning: {file}"
                ),
                "46733123454" => assert!(
                    file == "docs/runbooks/live-sandbox-test.md"
                        || file == "docs/status/verification/2026-09-15.md",
                    "the sandbox MSISDN is exempt where it is a phone number, not here: {file}"
                ),
                other => panic!("an exempt id with no reasoning in this test: {other} in {file}"),
            }
        }
    }

    /// The MSISDN exemption, driven through the same function the gate
    /// filters with: in the two documents that name it, the number is not a
    /// claim; written anywhere else — another runbook, another verification
    /// page — the same eleven digits are a run again and get resolved. The
    /// path is matched exactly, not as a prefix, which the `.bak` case pins.
    /// And the exemption is a pair, not a file: a real run cited in the
    /// runbook is still checked.
    #[test]
    fn the_sandbox_msisdn_is_exempt_only_in_the_files_that_name_it() {
        let line = "2. Enter the MTN-sandbox test MSISDN **`46733123454`** and submit.\n";
        for exempt in [
            "docs/runbooks/live-sandbox-test.md",
            "docs/status/verification/2026-09-15.md",
        ] {
            assert!(
                claims_in(exempt, line, &aliases()).is_empty(),
                "{exempt} names the MSISDN and must not send it to GitHub"
            );
        }
        for elsewhere in [
            "docs/runbooks/release.md",
            "docs/status/verification/2026-10-22.md",
            "docs/runbooks/live-sandbox-test.md.bak",
        ] {
            assert_eq!(
                claims_in(elsewhere, line, &aliases()),
                vec![Citation {
                    kind: CitationKind::Run,
                    id: "46733123454".to_owned(),
                    line: 1,
                }],
                "{elsewhere} does not name the MSISDN, so the digits are a run to resolve"
            );
        }
        assert_eq!(
            claims_in(
                "docs/runbooks/live-sandbox-test.md",
                "run `33929374661` settled; payer `46733123454`.\n",
                &aliases()
            ),
            vec![Citation {
                kind: CitationKind::Run,
                id: "33929374661".to_owned(),
                line: 1,
            }],
            "the pair exempts one id in one file, not the file"
        );
    }
}

#[cfg(test)]
mod npm_scope_tests {
    use super::*;
    use crate::signing_key_tests::TempDir;

    /// A throwaway git repository holding `files`, all staged — the same
    /// device `link_tests` uses, and for the same reason: [`tracked_paths`]
    /// reads the index, so "tracked" is exercised rather than stubbed.
    fn repo_with(files: &[(&str, &str)]) -> TempDir {
        let dir = TempDir::new("verify-npm-scope");
        for (path, contents) in files {
            let full = dir.path().join(path);
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent).expect("the parent directory is creatable");
            }
            fs::write(&full, contents).expect("the file is writable");
        }
        for args in [["init", "-q"], ["add", "-A"]] {
            let status = std::process::Command::new("git")
                .args(args)
                .current_dir(dir.path())
                .status()
                .expect("git is on PATH — verify-links needs it too");
            assert!(status.success(), "git {args:?} failed");
        }
        dir
    }

    /// A manifest that satisfies every rule, with `edit` applied to it first.
    fn publishable(edit: impl Fn(String) -> String) -> String {
        edit(
            r#"{
  "name": "@vaam-apps/vpay-sdk",
  "version": "0.1.0",
  "license": "Apache-2.0",
  "publishConfig": {
    "access": "public"
  },
  "repository": {
    "type": "git",
    "url": "git+https://github.com/vaam-apps/vpay.git"
  },
  "main": "./dist/index.js",
  "scripts": {
    "build": "tsc -p tsconfig.build.json",
    "prepack": "pnpm run build"
  },
  "files": [
    "dist",
    "README.md"
  ]
}
"#
            .to_owned(),
        )
    }

    #[test]
    fn a_manifest_meeting_every_rule_passes() {
        let repo = repo_with(&[("sdks/nodejs/package.json", &publishable(|m| m))]);
        assert!(verify_npm_scope(repo.path()).is_ok());
    }

    /// **The decisive case.** `publishConfig.access` is the one line between
    /// `npm publish` and a scoped package's default `restricted`. Deleting it
    /// on 2026-09-05 was caught by nothing else in this repository — not the
    /// lockfile, not the typechecks, not the other five gates. Delete the
    /// `publishConfig` arm of [`verify_npm_scope`] and this test fails.
    #[test]
    fn a_publishable_package_without_publish_access_fails() {
        let manifest = publishable(|m| {
            m.replace(
                "  \"publishConfig\": {\n    \"access\": \"public\"\n  },\n",
                "",
            )
        });
        let repo = repo_with(&[("sdks/nodejs/package.json", &manifest)]);
        let error = verify_npm_scope(repo.path()).expect_err("no publishConfig.access");
        assert!(
            error.contains("no `publishConfig.access`") && error.contains("restricted"),
            "the message must name the field and why it matters: {error}"
        );
    }

    /// `"access": "restricted"` is not "absent", and it fails for its own
    /// reason — a scoped package published restricted is a paid feature and a
    /// merchant cannot install it.
    #[test]
    fn a_publishable_package_declaring_restricted_access_fails() {
        let manifest = publishable(|m| m.replace("\"public\"", "\"restricted\""));
        let repo = repo_with(&[("sdks/nodejs/package.json", &manifest)]);
        let error = verify_npm_scope(repo.path()).expect_err("restricted access");
        assert!(error.contains("\"restricted\""), "{error}");
    }

    /// The rename's own property: a publishable package carries the new
    /// scope. Reverting `sdks/stripe-js`'s own `name` was **not** caught by
    /// `pnpm install --frozen-lockfile` (measured 2026-09-05: exit 0), because
    /// pnpm keys `importers` by directory and a workspace package's own name
    /// never reaches the lockfile.
    #[test]
    fn a_publishable_package_under_the_old_scope_fails() {
        let manifest = publishable(|m| m.replace("@vaam-apps/vpay-sdk", "@acme/sdk"));
        let repo = repo_with(&[("sdks/nodejs/package.json", &manifest)]);
        let error = verify_npm_scope(repo.path()).expect_err("wrong scope");
        assert!(
            error.contains("is not named under `@vaam-apps/vpay-`"),
            "{error}"
        );
    }

    /// The rule that keeps `sdks/stripe-compat` honest: it is a conformance
    /// suite whose `src/` is five `*.compat.test.ts` files, it has no build
    /// and no `files`, and `pnpm pack` therefore puts those tests in the
    /// tarball. A package in that state must not advertise publish-readiness.
    #[test]
    fn a_private_package_declaring_publish_config_fails() {
        let manifest = r#"{
  "name": "@vaam-apps/vpay-stripe-compat",
  "private": true,
  "publishConfig": {
    "access": "public"
  }
}
"#;
        let repo = repo_with(&[("sdks/stripe-compat/package.json", manifest)]);
        let error = verify_npm_scope(repo.path()).expect_err("private + publishConfig");
        assert!(error.contains("must not advertise"), "{error}");
    }

    /// The same package, with the flag and nothing else, is fine — the gate
    /// objects to the claim, not to the package.
    #[test]
    fn a_private_package_without_publish_config_passes() {
        let manifest =
            "{\n  \"name\": \"@vaam-apps/vpay-stripe-compat\",\n  \"private\": true\n}\n";
        let repo = repo_with(&[("sdks/stripe-compat/package.json", manifest)]);
        assert!(verify_npm_scope(repo.path()).is_ok());
    }

    /// No `files` allowlist means `npm pack` ships everything the directory
    /// holds, tests included.
    #[test]
    fn a_publishable_package_without_a_files_allowlist_fails() {
        let manifest = publishable(|m| {
            m.replace(
                "  \"files\": [\n    \"dist\",\n    \"README.md\"\n  ]\n",
                "  \"x\": 1\n",
            )
        });
        let repo = repo_with(&[("sdks/nodejs/package.json", &manifest)]);
        let error = verify_npm_scope(repo.path()).expect_err("no files allowlist");
        assert!(
            error.contains("would ship its sources and its tests"),
            "{error}"
        );
    }

    /// **The second decisive case.** `dist/` is gitignored, so a clone that
    /// has never run a build packs a tarball of README and LICENSE with
    /// `main` pointing at nothing. Measured on 2026-09-05 against the tree
    /// this gate was added to: with `sdks/nodejs/dist` removed, `pnpm pack`
    /// produced 14 934 bytes containing `LICENSE`, `package.json`,
    /// `README.md` and one script — no JavaScript at all.
    #[test]
    fn a_publishable_package_without_a_prepack_build_fails() {
        let manifest = publishable(|m| m.replace(",\n    \"prepack\": \"pnpm run build\"", ""));
        let repo = repo_with(&[("sdks/nodejs/package.json", &manifest)]);
        let error = verify_npm_scope(repo.path()).expect_err("no prepack");
        assert!(
            error.contains("no `prepack` script") && error.contains("gitignored"),
            "the message must say what is missing and why it matters: {error}"
        );
    }

    /// A `prepack` that does not build is not a `prepack`.
    #[test]
    fn a_publishable_package_whose_prepack_does_not_build_fails() {
        let manifest = publishable(|m| m.replace("\"pnpm run build\"", "\"echo hi\""));
        let repo = repo_with(&[("sdks/nodejs/package.json", &manifest)]);
        let error = verify_npm_scope(repo.path()).expect_err("prepack does not build");
        assert!(error.contains("which does not build"), "{error}");
    }

    /// An entry point that does not resolve into the built output makes the
    /// tarball useless to an installer even when everything else is right.
    #[test]
    fn a_publishable_package_whose_main_is_not_in_dist_fails() {
        let manifest = publishable(|m| m.replace("./dist/index.js", "./src/index.ts"));
        let repo = repo_with(&[("sdks/nodejs/package.json", &manifest)]);
        let error = verify_npm_scope(repo.path()).expect_err("main outside dist");
        assert!(error.contains("does not point into `dist/`"), "{error}");
    }

    /// A retired name in a live document is a reference that resolves to
    /// nothing, and the gate locates it by file and line.
    #[test]
    fn a_retired_name_in_a_live_file_fails() {
        let repo = repo_with(&[
            ("sdks/nodejs/package.json", &publishable(|m| m)),
            ("README.md", "Install it:\n\n    pnpm add @vpay/sdk\n"),
        ]);
        let error = verify_npm_scope(repo.path()).expect_err("retired name in README");
        assert!(error.contains("README.md:3: @vpay/sdk"), "{error}");
    }

    /// The other half: the identical text under `docs/plans/` is a dated
    /// record of a command that really was run under that spelling, and
    /// rewriting it would falsify the record. Delete `docs/plans/` from
    /// [`NPM_RETIRED_NAME_ALLOWED`] and this test fails.
    #[test]
    fn the_same_retired_name_under_docs_plans_passes() {
        let repo = repo_with(&[
            ("sdks/nodejs/package.json", &publishable(|m| m)),
            (
                "docs/plans/step9-notes/lane-5.md",
                "Ran `pnpm --filter @vpay/sdk build` on 2026-09-04.\n",
            ),
        ]);
        assert!(verify_npm_scope(repo.path()).is_ok());
    }

    /// The same again for the status archive, which is where that record
    /// actually lives since 2026-09-11.
    ///
    /// `docs/status.md`'s gate narrative — including the dated entry that
    /// spells the retired names it renamed — moved to `docs/status/gates.md`
    /// when the page was split, and this gate failed on seven occurrences the
    /// moment it did, because the allowlist is prefix-matched and
    /// `docs/status.md` does not cover `docs/status/`. Delete `docs/status/`
    /// from [`NPM_RETIRED_NAME_ALLOWED`] and this test fails.
    #[test]
    fn the_same_retired_name_under_the_docs_status_archive_passes() {
        let repo = repo_with(&[
            ("sdks/nodejs/package.json", &publishable(|m| m)),
            (
                "docs/status/gates.md",
                "Renamed `@vpay/sdk` to `@vaam-apps/vpay-sdk` on 2026-09-05.\n",
            ),
        ]);
        assert!(verify_npm_scope(repo.path()).is_ok());
    }

    /// And the widening is exactly one directory: a retired name in a document
    /// whose path merely *starts like* the archive's is still a reference that
    /// resolves to nothing, and is still refused.
    #[test]
    fn a_retired_name_in_a_path_that_only_looks_like_the_status_archive_fails() {
        let repo = repo_with(&[
            ("sdks/nodejs/package.json", &publishable(|m| m)),
            ("docs/statuses.md", "Install `@vpay/sdk`.\n"),
        ]);
        let error = verify_npm_scope(repo.path()).expect_err("not the status archive");
        assert!(error.contains("docs/statuses.md:1: @vpay/sdk"), "{error}");
    }

    /// The text matcher reads only *top-level* keys, so a `"private": true`
    /// nested inside some other object cannot make a publishable package look
    /// private and skip every rule above.
    #[test]
    fn a_nested_private_key_does_not_exempt_a_package() {
        let manifest = publishable(|m| {
            m.replace(
                "  \"main\": \"./dist/index.js\",\n",
                "  \"nested\": {\n    \"private\": true\n  },\n  \"main\": \"./dist/index.js\",\n",
            )
            .replace("  \"license\": \"Apache-2.0\",\n", "")
        });
        let repo = repo_with(&[("sdks/nodejs/package.json", &manifest)]);
        let error = verify_npm_scope(repo.path()).expect_err("still publishable, and unlicensed");
        assert!(error.contains("no `license` field"), "{error}");
    }

    /// `publishConfig.access` is read from *that* object, not from the first
    /// `"access"` anywhere in the file.
    #[test]
    fn access_is_read_from_publish_config_and_not_from_a_neighbour() {
        let manifest = publishable(|m| {
            m.replace(
                "  \"publishConfig\": {\n    \"access\": \"public\"\n  },\n",
                "  \"someOtherThing\": {\n    \"access\": \"public\"\n  },\n",
            )
        });
        let repo = repo_with(&[("sdks/nodejs/package.json", &manifest)]);
        let error = verify_npm_scope(repo.path()).expect_err("the access is a neighbour's");
        assert!(error.contains("no `publishConfig.access`"), "{error}");
    }
}

#[cfg(test)]
mod serde_tests {
    use super::*;
    use crate::signing_key_tests::TempDir;

    /// The pipeline the gate runs each source file through, so a test drives
    /// exactly what production does rather than a simplification of it.
    fn scan(source: &str) -> Vec<SerdeType> {
        scan_serde_types(&blank_cfg_test_items(&strip_comments(source)))
    }

    fn find<'a>(found: &'a [SerdeType], name: &str) -> &'a SerdeType {
        found
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("`{name}` was not scanned at all: {found:?}"))
    }

    /// An exemption table with the given rows, in the shape the ADR writes it.
    fn table(rows: &[(&str, &str, &str)]) -> String {
        let mut doc =
            format!("# ADR\n\n| {SERDE_EXEMPTION_MARKER} | File | Reason |\n|---|---|---|\n");
        for (name, file, reason) in rows {
            doc.push_str(&format!("| `{name}` | `{file}` | {reason} |\n"));
        }
        doc
    }

    /// Builds a one-crate tree with one source file and one ADR.
    fn tree(dir: &TempDir, source: &str, adr: &str) -> PathBuf {
        let root = dir.path();
        let src = root.join(LIBRARY_CRATES_DIR).join("probe/src");
        fs::create_dir_all(&src).expect("the temp tree is creatable");
        fs::create_dir_all(root.join(SERDE_ADR)).expect("the temp tree is creatable");
        fs::write(src.join("lib.rs"), source).expect("the source file is writable");
        fs::write(root.join(SERDE_ADR).join("table.md"), adr).expect("the ADR is writable");
        root.to_path_buf()
    }

    #[test]
    fn a_type_with_the_attribute_complies() {
        let found = scan(
            "#[derive(Serialize)]\n#[serde(rename_all = \"snake_case\")]\npub struct A {\n    a_b: u8,\n}\n",
        );
        assert!(find(&found, "A").complies());
    }

    #[test]
    fn a_type_without_the_attribute_does_not() {
        let found = scan("#[derive(Serialize)]\npub struct A {\n    a_b: u8,\n}\n");
        assert!(!find(&found, "A").complies());
    }

    /// The mutation the notes record: deleting the attribute from a type that
    /// has no exemption must make the gate name it.
    #[test]
    fn deleting_the_attribute_is_visible_to_the_gate_itself() {
        let dir = TempDir::new("verify-serde-mutation");
        let with = "#[derive(Serialize)]\n#[serde(rename_all = \"snake_case\")]\npub struct Payload {\n    charge_id: String,\n}\n";
        let root = tree(&dir, with, &table(&[]));
        verify_serde(&root).expect("a type carrying the attribute passes");

        let without = "#[derive(Serialize)]\npub struct Payload {\n    charge_id: String,\n}\n";
        fs::write(
            root.join(LIBRARY_CRATES_DIR).join("probe/src/lib.rs"),
            without,
        )
        .expect("the source file is writable");
        let error = verify_serde(&root).expect_err("the attribute is gone");
        assert!(
            error.contains("`Payload`") && error.contains("probe/src/lib.rs:2"),
            "the gate must name the type and the line: {error}"
        );
    }

    /// The second way to comply: every field pinned by name. `Payer` in
    /// `vpay-adapter-mtn-momo` is written this way and must not be forced
    /// into an exemption row.
    #[test]
    fn renaming_every_field_complies_without_the_blanket_attribute() {
        let found = scan(
            "#[derive(Serialize)]\nstruct Payer {\n    \
             #[serde(rename = \"partyIdType\")]\n    party_id_type: &'static str,\n    \
             #[serde(rename = \"partyId\")]\n    party_id: String,\n}\n",
        );
        assert!(find(&found, "Payer").complies());
    }

    #[test]
    fn renaming_only_some_fields_does_not_comply() {
        let found = scan(
            "#[derive(Serialize)]\nstruct RequestToPay {\n    amount: String,\n    \
             #[serde(rename = \"externalId\")]\n    external_id: String,\n}\n",
        );
        assert!(
            !find(&found, "RequestToPay").complies(),
            "one renamed field must not vouch for the others — that is the \
             silent-wire-break case the rule exists for"
        );
    }

    /// A tuple struct and a unit struct serialise no name, so the attribute
    /// would rename nothing.
    #[test]
    fn a_tuple_or_unit_struct_needs_no_attribute() {
        let found = scan(
            "#[derive(Serialize)]\npub struct Cents(i64);\n#[derive(Serialize)]\npub struct Empty;\n",
        );
        assert!(find(&found, "Cents").complies());
        assert!(find(&found, "Empty").complies());
    }

    /// An enum's variants *are* serialised, so the same shape is not a free
    /// pass there.
    #[test]
    fn an_enum_with_bare_variants_does_not_comply() {
        let found =
            scan("#[derive(Serialize)]\npub enum Kind {\n    PollCharge,\n    Resubmit,\n}\n");
        let kind = find(&found, "Kind");
        assert_eq!(kind.shape, DeclShape::Variants);
        assert!(!kind.complies());
    }

    /// `rename_all = "UPPERCASE"` is a decision about somebody else's
    /// vocabulary (`vpay_core::Currency`, ISO-4217). It is not compliance —
    /// the ADR wants it in the table where a reviewer sees it.
    #[test]
    fn a_different_rename_all_is_not_compliance() {
        let found = scan(
            "#[derive(Serialize)]\n#[serde(rename_all = \"UPPERCASE\")]\npub enum Currency {\n    Xaf,\n}\n",
        );
        let currency = find(&found, "Currency");
        assert_eq!(currency.rename_all.as_deref(), Some("UPPERCASE"));
        assert!(!currency.complies());
    }

    #[test]
    fn a_type_without_a_serde_derive_is_out_of_scope() {
        let found = scan("#[derive(Debug, Clone)]\npub struct NotOnTheWire {\n    a_b: u8,\n}\n");
        assert!(
            found.is_empty(),
            "a type nothing serialises is not this rule's business: {found:?}"
        );
    }

    #[test]
    fn a_qualified_derive_is_still_a_serde_derive() {
        let found = scan("#[derive(Debug, serde::Deserialize)]\npub struct A {\n    a_b: u8,\n}\n");
        assert_eq!(found.len(), 1, "{found:?}");
    }

    /// A doc comment quoting the attribute must not satisfy the check — the
    /// two adapters' wire modules both *describe* it at length in prose.
    #[test]
    fn a_comment_quoting_the_attribute_satisfies_nothing() {
        let found = scan(
            "/// No `#[serde(rename_all = \"snake_case\")]` in this file, ever.\n\
             #[derive(Serialize)]\npub struct A {\n    a_b: u8,\n}\n",
        );
        assert!(!find(&found, "A").complies());
    }

    /// A type declared under `#[cfg(test)]` reaches no wire, and — the
    /// direction that matters — the line numbers of everything after it must
    /// not move.
    #[test]
    fn test_types_are_invisible_and_do_not_renumber_the_file() {
        let source = "#[cfg(test)]\nmod tests {\n    #[derive(Serialize)]\n    \
                      pub struct Fixture {\n        a_b: u8,\n    }\n}\n\
                      #[derive(Serialize)]\npub struct Real {\n    a_b: u8,\n}\n";
        let found = scan(source);
        assert_eq!(found.len(), 1, "only the shipping type counts: {found:?}");
        assert_eq!(found.first().map(|t| t.line), Some(9));
    }

    #[test]
    fn an_exemption_lets_a_non_compliant_type_pass() {
        let dir = TempDir::new("verify-serde-exempt");
        let root = tree(
            &dir,
            "#[derive(Deserialize)]\npub struct CallbackBody {\n    pay_token: String,\n}\n",
            &table(&[(
                "CallbackBody",
                "backends/crates/probe/src/lib.rs",
                "models Orange's wire",
            )]),
        );
        verify_serde(&root).expect("an exempted type passes");
    }

    /// The mutation: delete the row of a type that still needs it.
    #[test]
    fn deleting_a_needed_exemption_fails() {
        let dir = TempDir::new("verify-serde-deleted-row");
        let root = tree(
            &dir,
            "#[derive(Deserialize)]\npub struct CallbackBody {\n    pay_token: String,\n}\n",
            &table(&[]),
        );
        let error = verify_serde(&root).expect_err("the row is gone and the type still needs it");
        assert!(error.contains("`CallbackBody`"), "{error}");
    }

    /// The other direction, which is the one that rots: a row for a type that
    /// now complies.
    #[test]
    fn an_exemption_for_a_complying_type_fails() {
        let dir = TempDir::new("verify-serde-stale-row");
        let root = tree(
            &dir,
            "#[derive(Deserialize)]\n#[serde(rename_all = \"snake_case\")]\npub struct A {\n    a_b: u8,\n}\n",
            &table(&[("A", "backends/crates/probe/src/lib.rs", "no longer true")]),
        );
        let error = verify_serde(&root).expect_err("the exemption is stale");
        assert!(
            error.contains("exempted but complies"),
            "the message must say which direction failed: {error}"
        );
    }

    /// And a row for a type that does not exist at all — what a rename or a
    /// deletion leaves behind.
    #[test]
    fn an_exemption_naming_nothing_fails() {
        let dir = TempDir::new("verify-serde-phantom-row");
        let root = tree(
            &dir,
            "#[derive(Deserialize)]\n#[serde(rename_all = \"snake_case\")]\npub struct A {\n    a_b: u8,\n}\n",
            &table(&[("Deleted", "backends/crates/probe/src/lib.rs", "stale")]),
        );
        let error = verify_serde(&root).expect_err("the exemption names nothing");
        assert!(error.contains("found no such serialisable type"), "{error}");
    }

    #[test]
    fn an_exemption_with_no_reason_fails() {
        let dir = TempDir::new("verify-serde-blank-reason");
        let root = tree(
            &dir,
            "#[derive(Deserialize)]\npub struct CallbackBody {\n    pay_token: String,\n}\n",
            &table(&[("CallbackBody", "backends/crates/probe/src/lib.rs", "  ")]),
        );
        let error = verify_serde(&root).expect_err("the reason is blank");
        assert!(error.contains("carries no reason"), "{error}");
    }

    /// The file column is part of the key: two crates each have a
    /// `CallbackBody` and a `TokenResponse`, and an exemption for one must not
    /// silently cover the other.
    #[test]
    fn an_exemption_is_keyed_by_file_as_well_as_name() {
        let dir = TempDir::new("verify-serde-two-files");
        let root = dir.path();
        for crate_name in ["mtn", "orange"] {
            let src = root.join(LIBRARY_CRATES_DIR).join(crate_name).join("src");
            fs::create_dir_all(&src).expect("the temp tree is creatable");
            fs::write(
                src.join("wire.rs"),
                "#[derive(Deserialize)]\npub struct CallbackBody {\n    pay_token: String,\n}\n",
            )
            .expect("the source file is writable");
        }
        fs::create_dir_all(root.join(SERDE_ADR)).expect("the temp tree is creatable");
        fs::write(
            root.join(SERDE_ADR).join("table.md"),
            table(&[(
                "CallbackBody",
                "backends/crates/mtn/src/wire.rs",
                "models MTN's wire",
            )]),
        )
        .expect("the ADR is writable");
        let error = verify_serde(root).expect_err("only one of the two is exempted");
        assert!(
            error.contains("backends/crates/orange/src/wire.rs"),
            "the unexempted twin must fail: {error}"
        );
        assert!(
            !error.contains("backends/crates/mtn/src/wire.rs"),
            "the exempted one must not: {error}"
        );
    }

    /// A missing ADR is a red gate, not an empty exemption list: an empty list
    /// would fail every exempted type at once and name the wrong cause.
    #[test]
    fn a_missing_adr_fails_rather_than_exempting_nothing() {
        let dir = TempDir::new("verify-serde-no-adr");
        let root = dir.path();
        fs::create_dir_all(root.join(LIBRARY_CRATES_DIR).join("probe/src"))
            .expect("the temp tree is creatable");
        let error = verify_serde(root).expect_err("the ADR is absent");
        assert!(error.contains(SERDE_ADR), "{error}");
    }

    /// The repository's own tree passes. Not a tautology: this is what turns
    /// the exemption table into a two-directional record of the real code
    /// rather than a document.
    #[test]
    fn the_repositorys_own_tree_passes() {
        verify_serde(&repo_root()).expect("the workspace complies with ADR-0016 standard 3");
    }

    #[test]
    fn generic_parameters_are_crossed_rather_than_read_as_a_body() {
        let found = scan(
            "#[derive(Serialize)]\n#[serde(rename_all = \"snake_case\")]\npub struct Req<'a> {\n    merchant_key: &'a str,\n}\n",
        );
        let req = find(&found, "Req");
        assert_eq!(req.shape, DeclShape::NamedFields);
        assert!(req.complies());
    }

    #[test]
    fn a_comma_inside_a_generic_argument_does_not_split_a_field() {
        assert_eq!(
            top_level_members(
                "#[serde(rename = \"a\")] a: Map<String, Value>, #[serde(rename = \"b\")] b: u8"
            )
            .len(),
            2
        );
        assert!(every_member_renamed(
            "#[serde(rename = \"a\")] a: Map<String, Value>, #[serde(rename = \"b\")] b: u8"
        ));
    }

    #[test]
    fn a_comma_inside_a_literal_does_not_split_a_field() {
        let body = "#[serde(rename = \"a,b\")] a: u8";
        assert_eq!(top_level_members(body).len(), 1);
    }

    #[test]
    fn rename_all_is_not_read_as_a_per_field_rename() {
        assert!(
            !every_member_renamed("#[serde(rename_all = \"snake_case\")] a_b: u8"),
            "`rename_all` on a field is not a `rename`; treating it as one \
             would make the blanket attribute vouch for itself"
        );
    }
}

#[cfg(test)]
mod repository_tests {
    use super::*;
    use crate::signing_key_tests::TempDir;

    fn scanned(source: &str) -> String {
        blank_cfg_test_items(&strip_comments(source))
    }

    /// A crate with one repository trait, one implementation of it, one store
    /// that only holds a pool, and one row struct that is neither.
    const DB: &str = "\
pub trait Charges: Send + Sync {}
pub(crate) struct PgRepositories {
    pool: PgPool,
}
impl Charges for crate::repository::PgRepositories {}
pub(crate) struct SqlClientAssertionStore {
    pool: PgPool,
}
pub struct PendingTransaction(Transaction<'static, Postgres>);
impl TxRepositories for PendingTransaction {}
pub struct ChargeRow {
    id: String,
    amount: i64,
}
";

    /// The evasion measured on 2026-09-05: both spellings of "publish a
    /// second name for it" cleared the gate as first written, because it
    /// matches names textually and neither name is the type's own.
    ///
    /// Driven end to end rather than through [`concrete_repository_types`]
    /// alone, because the claim being pinned is about the *gate*, and a unit
    /// test of the set would still pass if the set stopped being consulted.
    #[test]
    fn a_name_the_db_crate_publishes_for_an_implementation_is_that_implementation() {
        for alias in [
            "pub use repository::PgRepositories as Repos;",
            "pub type Repos = crate::repository::PgRepositories;",
        ] {
            let dir = TempDir::new("verify-repositories-alias");
            let root = dir.path();
            let db = root.join("backends/crates/vpay-db/src");
            let api = root.join("backends/crates/vpay-api/src");
            fs::create_dir_all(&db).expect("the temp tree is creatable");
            fs::create_dir_all(&api).expect("the temp tree is creatable");
            fs::create_dir_all(root.join("backends/apps")).expect("the temp tree is creatable");
            fs::write(db.join("lib.rs"), format!("{DB}{alias}\n"))
                .expect("the source file is writable");

            let found = concrete_repository_types(&[scanned(&format!("{DB}{alias}\n"))]);
            assert!(
                found.contains("Repos"),
                "`{alias}` publishes a second name for PgRepositories: {found:?}"
            );

            fs::write(api.join("op.rs"), "use vpay_db::Repos;\n")
                .expect("the source file is writable");
            let error = verify_repositories(root)
                .expect_err("a consumer naming the alias holds the implementation");
            assert!(
                error.contains("vpay-api/src/op.rs:1") && error.contains("Repos"),
                "the gate must name the alias and where it was reached: {error}"
            );
        }
    }

    /// An alias of an alias is still a name for the same implementation, and
    /// an alias of something that is *not* one stays out of the set — the
    /// fixpoint must not become "every `pub type` in the crate".
    #[test]
    fn aliases_chain_to_a_fixpoint_and_stop_at_types_that_are_not_implementations() {
        let source = format!(
            "{DB}\
pub type First = PgRepositories;
pub type Second = First;
pub type Rows = Vec<ChargeRow>;
pub type TxFuture<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;
"
        );
        let found = concrete_repository_types(&[scanned(&source)]);
        assert!(found.contains("First"), "{found:?}");
        assert!(found.contains("Second"), "one hop is not enough: {found:?}");
        assert!(
            !found.contains("Rows"),
            "a container of a row struct is not a repository implementation: {found:?}"
        );
        assert!(
            !found.contains("TxFuture"),
            "the assignment's `=` is the one at depth zero, not the one inside \
             `Output = T`: {found:?}"
        );
    }

    /// A *private* alias is not a route out of the crate, and reading it as
    /// one would put a name no consumer can spell into the failure message.
    #[test]
    fn a_private_alias_is_not_an_exported_name() {
        let found = concrete_repository_types(&[scanned(&format!(
            "{DB}type Local = PgRepositories;\nuse repository::PgRepositories as Inner;\n"
        ))]);
        assert!(!found.contains("Local"), "{found:?}");
        assert!(!found.contains("Inner"), "{found:?}");
    }

    #[test]
    fn both_signals_find_the_implementations_and_neither_finds_a_row() {
        let found = concrete_repository_types(&[scanned(DB)]);
        assert!(found.contains("PgRepositories"), "{found:?}");
        assert!(found.contains("SqlClientAssertionStore"), "{found:?}");
        assert!(found.contains("PendingTransaction"), "{found:?}");
        assert!(
            !found.contains("ChargeRow"),
            "a row struct carries columns, not a connection: {found:?}"
        );
    }

    /// The handle signal alone would miss a tuple-struct implementation's
    /// sibling and the trait signal alone would miss a store over a *foreign*
    /// trait. Both are needed, and this pins which one catches which.
    #[test]
    fn the_trait_signal_catches_what_the_handle_signal_cannot() {
        let source = "\
pub trait Jobs: Send + Sync {}
pub(crate) struct Delegating {
    inner: Arc<PgRepositories>,
}
impl Jobs for Delegating {}
";
        let found = concrete_repository_types(&[scanned(source)]);
        assert!(
            found.contains("Delegating"),
            "an implementation that reaches its pool indirectly is still an \
             implementation: {found:?}"
        );
    }

    #[test]
    fn a_trait_the_db_crate_does_not_declare_is_not_a_repository_trait() {
        let source = "pub struct Whatever {\n    name: String,\n}\nimpl Display for Whatever {}\n";
        assert!(concrete_repository_types(&[scanned(source)]).is_empty());
    }

    #[test]
    fn an_impl_header_splits_at_its_for() {
        assert_eq!(
            trait_impls("impl Charges for crate::repository::PgRepositories {}"),
            vec![("Charges".to_owned(), "PgRepositories".to_owned())]
        );
        assert_eq!(
            trait_impls("impl<'a> Jobs<'a> for Pg<'a> {}"),
            vec![("Jobs".to_owned(), "Pg".to_owned())]
        );
        assert!(
            trait_impls("impl<S: TransactionSource + ?Sized> UnitOfWork for S {}").is_empty(),
            "a blanket impl's target is the impl's own type parameter, not a type"
        );
        assert!(
            trait_impls("impl PgRepositories { fn new() {} }").is_empty(),
            "an inherent impl names no trait"
        );
    }

    /// The mutation the notes record: a `vpay-api` module that names a
    /// concrete implementation must fail, and the gate must say where.
    #[test]
    fn a_consumer_naming_a_concrete_type_fails_the_gate_itself() {
        let dir = TempDir::new("verify-repositories");
        let root = dir.path();
        let db = root.join("backends/crates/vpay-db/src");
        let api = root.join("backends/crates/vpay-api/src");
        fs::create_dir_all(&db).expect("the temp tree is creatable");
        fs::create_dir_all(&api).expect("the temp tree is creatable");
        fs::create_dir_all(root.join("backends/apps")).expect("the temp tree is creatable");
        fs::write(db.join("lib.rs"), DB).expect("the source file is writable");

        fs::write(
            api.join("op.rs"),
            "use vpay_db::Repositories;\nfn build(r: &dyn Repositories) {}\n",
        )
        .expect("the source file is writable");
        verify_repositories(root).expect("naming only the trait passes");

        fs::write(
            api.join("op.rs"),
            "use vpay_db::{Repositories, SqlClientAssertionStore};\n\
             fn build(pool: PgPool) {\n    SqlClientAssertionStore::new(pool);\n}\n",
        )
        .expect("the source file is writable");
        let error = verify_repositories(root).expect_err("the concrete type is named");
        assert!(
            error.contains("vpay-api/src/op.rs:1") && error.contains("SqlClientAssertionStore"),
            "the gate must name the file, the line and the type: {error}"
        );
        assert!(
            error.contains("vpay-api/src/op.rs:3"),
            "every site is reported, not just the first: {error}"
        );
    }

    /// A doc comment linking to the type is documentation, not a reach — and
    /// a `#[cfg(test)]` construction is a test's business. Both must pass, or
    /// the cheapest way to clear the gate is to delete an honest sentence.
    #[test]
    fn a_doc_link_and_a_test_construction_are_not_reaches() {
        let dir = TempDir::new("verify-repositories-prose");
        let root = dir.path();
        let db = root.join("backends/crates/vpay-db/src");
        let api = root.join("backends/crates/vpay-api/src");
        fs::create_dir_all(&db).expect("the temp tree is creatable");
        fs::create_dir_all(&api).expect("the temp tree is creatable");
        fs::create_dir_all(root.join("backends/apps")).expect("the temp tree is creatable");
        fs::write(db.join("lib.rs"), DB).expect("the source file is writable");
        fs::write(
            api.join("op.rs"),
            "/// Spent jtis go to `PgRepositories` — see vpay-db.\n\
             fn build() {}\n\
             #[cfg(test)]\nmod tests {\n    fn f() { PgRepositories::boxed(pool); }\n}\n",
        )
        .expect("the source file is writable");
        verify_repositories(root).expect("prose and test code are not reaches");
    }

    #[test]
    fn a_longer_name_is_a_different_type() {
        assert!(
            word_lines("let x: PgRepositoriesBuilder = ..;", "PgRepositories").is_empty(),
            "whole-word only"
        );
        assert_eq!(
            word_lines("a\nb\nPgRepositories\n", "PgRepositories"),
            vec![3]
        );
    }

    /// A moved `vpay-db` must fail rather than find nothing to look for.
    #[test]
    fn an_empty_db_crate_fails_rather_than_passing_vacuously() {
        let dir = TempDir::new("verify-repositories-empty");
        let root = dir.path();
        fs::create_dir_all(root.join("backends/crates/vpay-db/src"))
            .expect("the temp tree is creatable");
        let error = verify_repositories(root).expect_err("there is nothing to look for");
        assert!(error.contains("no repository implementation"), "{error}");
    }

    /// A store that holds CrateStack's runtime hub owns a connection just as
    /// surely as one holding a `PgPool`, and the first signal is the only one
    /// that can see it — such a helper implements no `vpay-db` trait, so the
    /// `impl … for` signal never fires.
    ///
    /// The second half is the one that would have been easy to get wrong:
    /// `CratestackError` and `CratestackContext` both appear in `vpay-db`'s
    /// `persistence` module, neither is a handle, and a substring match would
    /// have made every type mentioning either into a "repository
    /// implementation" — with the failure landing on whichever consumer
    /// legitimately names `vpay_db::PersistenceError`.
    #[test]
    fn a_cratestack_handle_is_a_handle_and_its_error_is_not() {
        let found = concrete_repository_types(&[scanned(
            "\
pub(crate) struct CsChargeStore {
    cs: Cratestack,
}
pub(crate) struct RawRuntimeStore {
    runtime: SqlxRuntime,
}
pub struct PersistenceError {
    inner: CratestackError,
}
pub struct Scoped {
    ctx: CratestackContext,
}
",
        )]);
        assert!(
            found.contains("CsChargeStore"),
            "a store over the generated runtime holds a connection: {found:?}"
        );
        assert!(
            found.contains("RawRuntimeStore"),
            "so does one over `SqlxRuntime` directly: {found:?}"
        );
        assert!(
            !found.contains("PersistenceError"),
            "`CratestackError` is not `Cratestack`; whole-identifier matching is what keeps a \
             public error type out of the set: {found:?}"
        );
        assert!(
            !found.contains("Scoped"),
            "`CratestackContext` is not a database handle either: {found:?}"
        );
    }

    /// A tree that invokes the schema macro from a private module passes, and
    /// both ways of publishing its expansion fail.
    ///
    /// **Measured on 2026-09-06, before this check existed: the gate printed
    /// `ok` for both mutations.** That is the whole argument for a third
    /// check — the module `include_server_schema!` creates is declared by no
    /// source file, so neither of the two declaration-reading signals, and no
    /// lint or rustdoc pass, has anything to object to.
    #[test]
    fn publishing_the_generated_schema_module_fails_the_gate_itself() {
        let dir = TempDir::new("verify-repositories-generated");
        let root = dir.path();
        let db = root.join("backends/crates/vpay-db/src");
        let api = root.join("backends/crates/vpay-api/src");
        fs::create_dir_all(&db).expect("the temp tree is creatable");
        fs::create_dir_all(&api).expect("the temp tree is creatable");
        fs::create_dir_all(root.join("backends/apps")).expect("the temp tree is creatable");
        fs::write(
            db.join("schema.rs"),
            "::cratestack::include_server_schema!(\"../../../schemas/vpay.cstack\", db = Postgres);\n",
        )
        .expect("the source file is writable");

        let private = format!("{DB}mod schema;\n");
        fs::write(db.join("lib.rs"), &private).expect("the source file is writable");
        verify_repositories(root).expect("a private module holding the macro is fine");

        // `pub(crate)` is not a leak, and the gate must not turn a rule about
        // what leaves the crate into a rule about spelling.
        fs::write(db.join("lib.rs"), format!("{DB}pub(crate) mod schema;\n"))
            .expect("the source file is writable");
        verify_repositories(root).expect("`pub(crate)` reaches no other crate");

        fs::write(db.join("lib.rs"), format!("{DB}pub mod schema;\n"))
            .expect("the source file is writable");
        let error = verify_repositories(root).expect_err("`pub mod` publishes the expansion");
        assert!(
            error.contains("pub mod schema;") && error.contains("standard 5"),
            "the gate must name the declaration and the standard: {error}"
        );

        fs::write(
            db.join("lib.rs"),
            format!("{private}pub use schema::cratestack_schema;\n"),
        )
        .expect("the source file is writable");
        let error = verify_repositories(root).expect_err("`pub use` publishes the expansion");
        assert!(
            error.contains("pub use") && error.contains("schema"),
            "the gate must name the re-export: {error}"
        );

        // A module the gate cannot find fails rather than passing vacuously —
        // the same instinct as `an_empty_db_crate_fails_rather_than_passing_vacuously`.
        fs::write(db.join("lib.rs"), DB).expect("the source file is writable");
        let error = verify_repositories(root).expect_err("the module is not declared at all");
        assert!(error.contains("declares no `mod schema;`"), "{error}");
    }

    /// A `pub use` of a *different* module whose name merely starts the same
    /// way is not a leak, and reporting one would train people to work around
    /// the gate.
    #[test]
    fn a_similarly_named_module_is_not_the_generated_one() {
        assert!(exported_use_lines_naming("pub use schema_helpers::Thing;\n", "schema").is_empty());
        assert!(exported_use_lines_naming("use schema::cratestack_schema;\n", "schema").is_empty());
        assert_eq!(
            exported_use_lines_naming("\n\npub use crate::schema::models::Charge;\n", "schema"),
            vec![3]
        );
        assert_eq!(
            exported_use_lines_naming("pub use {schema::A, other::B};\n", "schema"),
            vec![1]
        );
    }

    /// A `pub type` alias and a `pub fn` return type are two more ways out of
    /// the crate, and until 2026-09-06 the gate read neither.
    ///
    /// **Measured on the gate as it stood before this test existed: both
    /// compiled and both printed `ok`.** They are not hypothetical spellings —
    /// "make the module private and hand out a friendlier alias for the one
    /// type I need" is exactly what someone does while believing they are
    /// respecting standard 5, which is the same argument that justified the
    /// alias fixpoint in `concrete_repository_types`.
    ///
    /// The negative half is the one worth guarding: the field
    /// `PgRepositories` really has is `pub(crate) cs: crate::schema::…`, and a
    /// gate that reported it would be a gate people delete.
    #[test]
    fn a_public_signature_naming_the_generated_module_fails_the_gate_itself() {
        // Positive: the two evasions, in the two shapes they arrive in.
        assert_eq!(
            exported_signature_lines_naming(
                "pub type CratestackHandle = crate::schema::cratestack_schema::Cratestack;\n",
                "schema"
            ),
            vec![1]
        );
        assert_eq!(
            exported_signature_lines_naming(
                "pub fn handle(pool: PgPool) -> crate::schema::cratestack_schema::Cratestack {\n}\n",
                "schema"
            ),
            vec![1]
        );
        // A signature spread over several lines still anchors to its `pub fn`.
        assert_eq!(
            exported_signature_lines_naming(
                "pub fn handle(\n    pool: PgPool,\n) -> crate::schema::models::Charge {\n}\n",
                "schema"
            ),
            vec![1],
            "the reported line is the item's, not the continuation line that happens to name it"
        );
        // One item, two mentions, one violation.
        assert_eq!(
            exported_signature_lines_naming(
                "pub fn handle(pool: PgPool) -> crate::schema::cratestack_schema::Cratestack {\n    crate::schema::cratestack_schema::Cratestack::builder(pool).build()\n}\n",
                "schema"
            ),
            vec![1]
        );

        // Negative: the real crate's own uses of the module, neither of which
        // reaches another crate.
        assert!(
            exported_signature_lines_naming(
                "pub(crate) struct PgRepositories {\n    pub(crate) cs: crate::schema::cratestack_schema::Cratestack,\n}\n",
                "schema"
            )
            .is_empty(),
            "a `pub(crate)` field is what this crate actually holds"
        );
        assert!(
            exported_signature_lines_naming(
                "pub(crate) fn boxed(pool: PgPool) -> Arc<dyn Repositories> {\n    let cs = crate::schema::cratestack_schema::Cratestack::builder(pool).build();\n}\n",
                "schema"
            )
            .is_empty(),
            "naming the module inside a body is not publishing it"
        );
        assert!(
            exported_signature_lines_naming(
                "pub type Handle = crate::schema_helpers::Thing;\n",
                "schema"
            )
            .is_empty(),
            "whole-word matching, as everywhere else in this gate"
        );

        // And end to end, through the gate itself.
        let dir = TempDir::new("verify-repositories-signature");
        let root = dir.path();
        let db = root.join("backends/crates/vpay-db/src");
        fs::create_dir_all(&db).expect("the temp tree is creatable");
        fs::create_dir_all(root.join("backends/apps")).expect("the temp tree is creatable");
        fs::write(
            db.join("schema.rs"),
            "::cratestack::include_server_schema!(\"../../../schemas/vpay.cstack\", db = Postgres);\n",
        )
        .expect("the source file is writable");

        fs::write(
            db.join("lib.rs"),
            format!("{DB}mod schema;\npub type CratestackHandle = crate::schema::cratestack_schema::Cratestack;\n"),
        )
        .expect("the source file is writable");
        let error =
            verify_repositories(root).expect_err("a `pub type` publishes the generated runtime");
        assert!(
            error.contains("unrestricted `pub` item") && error.contains("standard 5"),
            "the gate must name the leak and the standard: {error}"
        );

        fs::write(
            db.join("lib.rs"),
            format!("{DB}mod schema;\npub(crate) type CratestackHandle = crate::schema::cratestack_schema::Cratestack;\n"),
        )
        .expect("the source file is writable");
        verify_repositories(root).expect("`pub(crate)` reaches no other crate");
    }

    #[test]
    fn the_repositorys_own_tree_passes() {
        verify_repositories(&repo_root()).expect("the workspace complies with ADR-0016 standard 5");
    }
}

#[cfg(test)]
mod toolchain_tests {
    use super::*;
    use crate::signing_key_tests::TempDir;

    /// The two files this gate reads, written into a throwaway tree.
    ///
    /// A real directory rather than two `&str`s passed to a helper: the check
    /// resolves both paths under `root`, and a fixture that skipped that
    /// would prove nothing about the gate CI runs.
    fn tree(channel_line: &str, dockerfile: &str) -> TempDir {
        let dir = TempDir::new("verify-toolchain");
        fs::create_dir_all(dir.path().join("backends")).expect("backends/ is creatable");
        fs::write(
            dir.path().join(TOOLCHAIN_FILE),
            format!("[toolchain]\n{channel_line}\ncomponents = [\"rustfmt\", \"clippy\"]\n"),
        )
        .expect("the toolchain file is writable");
        fs::write(dir.path().join(TOOLCHAIN_IMAGE_FILE), dockerfile)
            .expect("the Dockerfile is writable");
        for other in TOOLCHAIN_OTHER_IMAGE_FILES {
            let path = dir.path().join(other);
            fs::create_dir_all(path.parent().expect("a file has a parent"))
                .expect("its directory is creatable");
            // The same text, so a case about `backends/Dockerfile` is not
            // also a case about the shop's.
            fs::write(path, dockerfile).expect("the other Dockerfile is writable");
        }
        dir
    }

    /// The shape `backends/Dockerfile` actually has: one `FROM rust:` naming
    /// the compiler, and two stages built `FROM chef`.
    const FOUR_STAGES: &str = "\
# Version pin: authored and verified against rustc 1.98.0.
FROM rust:1.98.0-alpine3.22 AS chef
FROM chef AS planner
FROM chef AS builder
FROM scratch AS server
";

    /// The shop's `sealer` stage is held to the pin too: `backends/Dockerfile`
    /// agreeing is not enough.
    #[test]
    fn a_second_dockerfile_on_another_compiler_fails_naming_it() {
        let dir = tree("channel = \"1.98.0\"", FOUR_STAGES);
        fs::write(
            dir.path().join(TOOLCHAIN_OTHER_IMAGE_FILES[0]),
            "FROM rust:1.97.0-alpine3.22 AS sealer\n",
        )
        .expect("the other Dockerfile is writable");
        let error =
            verify_toolchain(dir.path()).expect_err("the shop image is a different compiler");
        assert!(error.contains(TOOLCHAIN_OTHER_IMAGE_FILES[0]), "{error}");
        assert!(error.contains("1.97.0"), "{error}");
    }

    #[test]
    fn a_dockerfile_naming_the_pinned_compiler_passes() {
        let dir = tree("channel = \"1.98.0\"", FOUR_STAGES);
        verify_toolchain(dir.path()).expect("the pin and the image agree");
    }

    /// **The decisive case, and it is the mutation that motivated this gate.**
    /// Measured on 2026-09-05 with the real files: `channel = "1.98.0"` and a
    /// `FROM rust:1.95.0-alpine3.22` left behind passed `cargo xtask verify` and
    /// `cargo xtask fmt-check`, and no other `cargo xtask ci` recipe reads either file.
    /// Delete the comparison in [`verify_toolchain`] and this test fails.
    #[test]
    fn a_dockerfile_left_on_the_old_compiler_fails() {
        let dir = tree(
            "channel = \"1.98.0\"",
            &FOUR_STAGES.replace("rust:1.98.0", "rust:1.95.0"),
        );
        let error = verify_toolchain(dir.path()).expect_err("the image is a compiler behind");
        assert!(
            error.contains("backends/Dockerfile:2")
                && error.contains("1.95.0")
                && error.contains("1.98.0"),
            "the message must name the line and both versions: {error}"
        );
    }

    /// The other direction: the Dockerfile moves and the pin does not. Same
    /// defect, and a gate that only caught one order would be half a gate.
    #[test]
    fn a_toolchain_file_left_behind_the_dockerfile_fails() {
        let dir = tree("channel = \"1.95.0\"", FOUR_STAGES);
        let error = verify_toolchain(dir.path()).expect_err("the pin is a compiler behind");
        assert!(
            error.contains("1.98.0") && error.contains("1.95.0"),
            "{error}"
        );
    }

    /// The Alpine base is deliberately outside this gate's subject: it moves
    /// on its own evidence, and a gate that refused an Alpine bump would be
    /// making a decision that is not its own.
    #[test]
    fn the_alpine_base_may_move_without_the_compiler() {
        let dir = tree(
            "channel = \"1.98.0\"",
            &FOUR_STAGES.replace("alpine3.22", "alpine3.23"),
        );
        verify_toolchain(dir.path()).expect("only the compiler is this gate's business");
    }

    /// A second `FROM rust:` line is the drift the one-literal design exists
    /// to prevent; if someone writes one anyway, it is checked too.
    #[test]
    fn every_from_rust_line_is_checked_not_only_the_first() {
        let dir = tree(
            "channel = \"1.98.0\"",
            &format!("{FOUR_STAGES}FROM rust:1.95.0-alpine3.22 AS second\n"),
        );
        let error = verify_toolchain(dir.path()).expect_err("the second line disagrees");
        assert!(error.contains("backends/Dockerfile:6"), "{error}");
    }

    /// The real header names `rust:1.98.0-alpine3.23` to record a tag that
    /// exists and was deliberately *not* taken, and `docs/` is full of the old
    /// pin in dated sentences; a gate that read prose would fail on the
    /// explanation of its own subject.
    ///
    /// Honest about its strength: this passes with the `#` filter in
    /// [`rust_from_instructions`] **and without it**, because a comment's `#`
    /// already displaces the keyword — measured by deleting the filter, which
    /// leaves all ten of these tests green. It pins the property rather than
    /// the mechanism, so a future parser that looked past a `#` would fail
    /// here.
    #[test]
    fn a_comment_naming_another_tag_is_not_an_instruction() {
        let dir = tree(
            "channel = \"1.98.0\"",
            &format!(
                "# `rust:1.98.0-alpine3.23` also exists and was NOT taken.\n# FROM rust:1.95.0-alpine3.22 AS old\n{FOUR_STAGES}"
            ),
        );
        verify_toolchain(dir.path()).expect("comments are prose, not instructions");
    }

    /// Dockerfile keywords are case-insensitive to the daemon, so they are
    /// here: a lower-case `from` would build and must not walk past the gate.
    ///
    /// The assertion is on the *message*, not merely on `is_err()`. Written as
    /// `expect_err` alone this test passed with the match made case-sensitive
    /// — the line stopped being an instruction, the "checks nothing" vacuity
    /// guard fired instead, and a red mutation read green. Found by running
    /// that mutation; the fix is that the error has to be the mismatch.
    #[test]
    fn a_lower_case_from_is_still_an_instruction() {
        let dir = tree(
            "channel = \"1.98.0\"",
            "from rust:1.95.0-alpine3.22 AS chef\n",
        );
        let error = verify_toolchain(dir.path()).expect_err("`from` builds exactly like `FROM`");
        assert!(
            error.contains("builds with 1.95.0"),
            "a lower-case `from` must be read as the instruction it is, not skipped into the empty-file failure: {error}"
        );
    }

    /// **Not vacuous.** A Dockerfile with no `rust:` image at all is a
    /// failure: a gate that passes because it found nothing to check reports
    /// success for a run in which nothing was checked.
    #[test]
    fn a_dockerfile_with_no_rust_image_fails_rather_than_passing_vacuously() {
        let dir = tree("channel = \"1.98.0\"", "FROM scratch AS server\n");
        let error = verify_toolchain(dir.path()).expect_err("nothing was checked");
        assert!(
            error.contains("checks nothing"),
            "the message must say why an empty check is a failure: {error}"
        );
    }

    /// An indented `channel` is invisible to the workflow's anchored `sed`,
    /// so it is invisible here: this gate must not pass on a file CI would
    /// read as empty.
    #[test]
    fn a_channel_line_ci_could_not_parse_fails() {
        let dir = tree("  channel = \"1.98.0\"", FOUR_STAGES);
        let error = verify_toolchain(dir.path()).expect_err("CI's sed is anchored");
        assert!(error.contains("sed"), "{error}");
    }

    /// The repository's own two files, not a fixture — the gate is only worth
    /// having if it reads what `cargo xtask verify` reads.
    #[test]
    fn the_repository_itself_passes() {
        verify_toolchain(&repo_root()).expect("this repository's own pin and image agree");
    }
}

/// Every way `verify-migrations` can fail, as a test rather than as a mutation
/// somebody ran by hand once and wrote down.
///
/// Each case here was first run against the real gate as a mutation of the
/// real tree (edit a byte in `0001`, add an unlisted `0099_x.sql`, delete a
/// manifest line, and so on); these are those mutations pinned, so deleting a
/// branch of [`check_migrations`] fails the build.
#[cfg(test)]
mod migration_manifest_tests {
    use super::{BTreeMap, check_migrations, sha256, verify_migrations};

    /// `sha256sum` of the empty input, so the fixture hashes below are
    /// checkable against the coreutils tool the manifest is written for.
    const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn on_disk(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(n, h)| ((*n).to_string(), (*h).to_string()))
            .collect()
    }

    #[test]
    fn the_empty_digest_is_the_one_sha256sum_writes() {
        assert_eq!(sha256(b""), EMPTY_SHA256);
    }

    #[test]
    fn a_manifest_that_matches_the_tree_passes() {
        let manifest = format!("{EMPTY_SHA256}  0001_a.sql\n{EMPTY_SHA256}  0002_b.sql\n");
        let counted = check_migrations(
            &manifest,
            &on_disk(&[("0001_a.sql", EMPTY_SHA256), ("0002_b.sql", EMPTY_SHA256)]),
        )
        .expect("manifest and tree agree");
        assert_eq!(counted, 2);
    }

    /// Mutation: edit a byte in an applied migration. The message must name
    /// the file — an operator reading CI output should not have to diff to
    /// find out which one.
    #[test]
    fn an_edited_migration_fails_and_names_the_file() {
        let manifest = format!("{EMPTY_SHA256}  0001_a.sql\n");
        let problems = check_migrations(&manifest, &on_disk(&[("0001_a.sql", &"a".repeat(64))]))
            .expect_err("an edited migration must fail");
        assert_eq!(problems.len(), 1);
        let only = problems.first().map_or("", String::as_str);
        assert!(only.contains("0001_a.sql"), "{problems:?}");
        assert!(only.contains("immutable"), "{problems:?}");
    }

    /// Mutation: add a migration and forget its manifest line. The message
    /// must carry the line to add, because the fix is otherwise a second
    /// command the contributor has to know.
    #[test]
    fn an_unlisted_migration_fails_with_the_line_to_add() {
        let problems = check_migrations("", &on_disk(&[("0099_x.sql", EMPTY_SHA256)]))
            .expect_err("an unlisted migration must fail");
        assert_eq!(problems.len(), 1);
        assert!(
            problems
                .first()
                .is_some_and(|p| p.contains(&format!("{EMPTY_SHA256}  0099_x.sql"))),
            "{problems:?}"
        );
    }

    /// Mutation: delete a manifest line. Reported as the unlisted file it
    /// makes, not silently.
    #[test]
    fn a_deleted_manifest_line_fails() {
        let manifest = format!("{EMPTY_SHA256}  0001_a.sql\n");
        let problems = check_migrations(
            &manifest,
            &on_disk(&[("0001_a.sql", EMPTY_SHA256), ("0002_b.sql", EMPTY_SHA256)]),
        )
        .expect_err("a missing line must fail");
        assert_eq!(problems.len(), 1);
        assert!(
            problems.first().is_some_and(|p| p.contains("0002_b.sql")),
            "{problems:?}"
        );
    }

    #[test]
    fn a_manifest_line_for_a_file_that_does_not_exist_fails() {
        let manifest = format!("{EMPTY_SHA256}  0098_ghost.sql\n");
        let problems =
            check_migrations(&manifest, &BTreeMap::new()).expect_err("a ghost line must fail");
        assert_eq!(problems.len(), 1);
        assert!(
            problems
                .first()
                .is_some_and(|p| p.contains("0098_ghost.sql")),
            "{problems:?}"
        );
    }

    /// Order is not part of the contract: the manifest is a set of claims
    /// about files, and `cargo xtask migrations-manifest` sorts, so a rebase that
    /// interleaves two branches' appends must not fail the build.
    #[test]
    fn manifest_order_does_not_matter() {
        let manifest = format!("{EMPTY_SHA256}  0002_b.sql\n{EMPTY_SHA256}  0001_a.sql\n");
        check_migrations(
            &manifest,
            &on_disk(&[("0001_a.sql", EMPTY_SHA256), ("0002_b.sql", EMPTY_SHA256)]),
        )
        .expect("a reordered manifest is the same manifest");
    }

    /// A `#` header is how the immutability rule reaches the contributor who
    /// opens the manifest to add a line. Before this, it was a malformed-line
    /// failure and the rule had nowhere to live.
    #[test]
    fn comments_and_blank_lines_are_allowed() {
        let manifest =
            format!("# applied migrations are immutable\n\n{EMPTY_SHA256}  0001_a.sql\n\n");
        check_migrations(&manifest, &on_disk(&[("0001_a.sql", EMPTY_SHA256)]))
            .expect("a commented manifest is a valid manifest");
    }

    /// Two lines for one file used to pass: the map kept the last and the
    /// stale one above it was invisible. A manifest that records two truths
    /// about the same file records neither.
    #[test]
    fn a_duplicate_manifest_line_fails() {
        let manifest = format!(
            "{}  0001_a.sql\n{EMPTY_SHA256}  0001_a.sql\n",
            "0".repeat(64)
        );
        let problems = check_migrations(&manifest, &on_disk(&[("0001_a.sql", EMPTY_SHA256)]))
            .expect_err("a duplicated file must fail");
        assert!(
            problems.iter().any(|p| p.contains("listed more than once")),
            "{problems:?}"
        );
    }

    #[test]
    fn a_hash_that_is_not_hex_fails() {
        let manifest = format!("{}  0001_a.sql\n", "z".repeat(64));
        let problems = check_migrations(&manifest, &on_disk(&[("0001_a.sql", EMPTY_SHA256)]))
            .expect_err("a non-hex hash must fail");
        assert!(
            problems.iter().any(|p| p.contains("invalid hash")),
            "{problems:?}"
        );
    }

    /// Every problem, not the first: a contributor who has drifted three files
    /// should be told about three.
    #[test]
    fn every_problem_is_reported_not_only_the_first() {
        let manifest = format!("{EMPTY_SHA256}  0001_a.sql\n{EMPTY_SHA256}  0098_ghost.sql\n");
        let problems = check_migrations(
            &manifest,
            &on_disk(&[
                ("0001_a.sql", &"a".repeat(64)),
                ("0099_x.sql", EMPTY_SHA256),
            ]),
        )
        .expect_err("three problems");
        assert_eq!(problems.len(), 3, "{problems:?}");
    }

    /// The repository's own manifest and its own `backends/migrations`, not a
    /// fixture — and specifically the case that made this gate unusable
    /// before: `backends/migrations/README.md` is not a migration, is not in
    /// the manifest, and must not fail the build.
    #[test]
    fn the_repository_itself_passes_with_a_readme_beside_the_migrations() {
        let root = super::repo_root();
        assert!(
            root.join("backends/migrations/README.md").is_file(),
            "this test is only meaningful while a non-.sql file sits in backends/migrations"
        );
        verify_migrations(&root).expect("this repository's own migrations match its manifest");
    }
}

/// Every way `verify-doc-counts` can fail, and the one way it passes.
///
/// The shape follows [`migration_tests`]: each case here was first driven as a
/// mutation of the real tree — change a cited number, point a marker at a
/// deleted file, invent a kind — and these are those mutations pinned, so
/// deleting a branch of [`verify_doc_counts`] or [`measure_count`] fails the
/// build rather than quietly widening what the gate tolerates.
///
/// The last test is the one this gate would be worthless without: it runs
/// against this repository's own documentation, the same way
/// [`verify_status_reports_both_directions_from_the_gate_itself`] does.
#[cfg(test)]
mod doc_count_tests {
    use super::*;
    use crate::signing_key_tests::TempDir;

    /// The opening delimiter, assembled rather than written out.
    ///
    /// Spelling `<!-- count:` as a literal in a file the gate reads is exactly
    /// the trap `AGENTS.md` fell into, and this module is a file the gate does
    /// not read — but the habit is worth keeping where a doc-comment example
    /// could one day be lifted into a `*.md`.
    fn marker(kind: &str, args: &str) -> String {
        if args.is_empty() {
            format!("<!-- count:{kind} -->")
        } else {
            format!("<!-- count:{kind} {args} -->")
        }
    }

    /// A throwaway tree, written file by file with its parent directories.
    ///
    /// A real directory rather than a string passed to a helper, for the same
    /// reason `toolchain_tests::tree` builds one: the gate resolves every
    /// marker argument under `root`, and a fixture that skipped that would
    /// prove nothing about the gate `cargo xtask verify` runs.
    fn tree(files: &[(&str, &str)]) -> TempDir {
        let dir = TempDir::new("verify-doc-counts");
        for (rel, body) in files {
            let path = dir.path().join(rel);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("the temp tree is creatable");
            }
            fs::write(&path, body).expect("the fixture file is writable");
        }
        dir
    }

    /// Two `#[tokio::test]`s, one of them indented, and a line that merely
    /// mentions the attribute in prose.
    const TWO_TOKIO_TESTS: &str = "\
// #[tokio::test] in a comment is still an attribute on its own line, and is
#[tokio::test]
async fn one() {}
    #[tokio::test]
    async fn two() {}
";

    // -- one passing marker of each of the six kinds --------------------

    #[test]
    fn a_tokio_test_count_that_agrees_passes() {
        let dir = tree(&[
            ("tests/x.rs", TWO_TOKIO_TESTS),
            (
                "docs/a.md",
                &format!(
                    "**2 cases** {} drive it\n",
                    marker("tokio-tests", "tests/x.rs")
                ),
            ),
        ]);
        verify_doc_counts(dir.path()).expect("2 cited, 2 measured");
    }

    #[test]
    fn a_files_with_suffix_count_that_agrees_passes() {
        let dir = tree(&[
            ("m/0001_a.sql", "-- a\n"),
            ("m/0002_b.sql", "-- b\n"),
            ("m/README.md", "not a migration and not a marker\n"),
            (
                "docs/a.md",
                &format!(
                    "There are 2 {} of them\n",
                    marker("files-with-suffix", "m .sql")
                ),
            ),
        ]);
        verify_doc_counts(dir.path()).expect("the README beside them is not a .sql file");
    }

    #[test]
    fn an_env_var_count_that_agrees_passes() {
        let dir = tree(&[
            (
                "config/application.yml",
                "# write every credential as a ${VAR} placeholder\nkey: ${MTN_API_KEY}\nagain: ${MTN_API_KEY}\nother: ${ORANGE_CLIENT_ID}\n",
            ),
            (
                "docs/a.md",
                &format!(
                    "Corrected 2026-09-20: 2 {} must be supplied\n",
                    marker("env-vars", "config/application.yml")
                ),
            ),
        ]);
        verify_doc_counts(dir.path())
            .expect("distinct, and the commented ${VAR} example is not one of them");
    }

    #[test]
    fn a_pub_async_fn_count_that_agrees_passes() {
        let dir = tree(&[
            (
                "sdk/resources.rs",
                "impl R {\n    pub async fn create() {}\n    pub async fn retrieve() {}\n    async fn private() {}\n}\n",
            ),
            (
                "docs/a.md",
                &format!(
                    "exposes **2** {} resource methods\n",
                    marker("pub-async-fn", "sdk/resources.rs")
                ),
            ),
        ]);
        verify_doc_counts(dir.path()).expect("a private async fn is not a resource method");
    }

    #[test]
    fn a_dir_entries_count_that_agrees_passes() {
        let dir = tree(&[
            ("docs/flows/one/page.md", "# one\n"),
            ("docs/flows/two/page.md", "# two\n"),
            ("docs/flows/loose.md", "# a file, not a directory\n"),
            (
                "docs/a.md",
                &format!(
                    "**2 of these are a directory** {}\n",
                    marker("dir-entries", "docs/flows")
                ),
            ),
        ]);
        verify_doc_counts(dir.path()).expect("files beside the directories are not counted");
    }

    #[test]
    fn a_verify_gates_count_that_agrees_passes() {
        let dir = tree(&[(
            "docs/a.md",
            &format!(
                "the gates are {} {}\n",
                verify_gate_count(tasks::VERIFY_GATES).expect("the list has gates"),
                marker("verify-gates", "")
            ),
        )]);
        verify_doc_counts(dir.path()).expect("the listed gates, with verify-docs subtracted");
    }

    /// The advisory report is subtracted, and the recipe line is the list.
    #[test]
    fn the_gate_tally_subtracts_the_advisory_report() {
        assert_eq!(
            verify_gate_count(&["verify-a", "verify-b", "verify-c", "verify-docs"]),
            Ok(3)
        );
    }

    /// **The case this whole measurer exists for.** This repository's tally has
    /// read "three", "ten", "thirteen" and "fourteen" and was wrong for days on
    /// each move; a `verify:` line nobody can find must fail loudly rather than
    /// measure zero, because a zero would quietly demand every document say
    /// zero to stay green.
    #[test]
    fn an_empty_gate_list_fails_rather_than_measuring_nothing() {
        let error = verify_gate_count(&["verify-docs"]).expect_err("no gate at all");
        assert!(error.contains("lists no gate at all"), "{error}");
        assert!(verify_gate_count(&[]).is_err());
    }

    // -- the five failure modes ----------------------------------------

    /// A mismatch names both numbers and the command that shows it, because a
    /// message that named only one leaves the reader guessing which to trust.
    #[test]
    fn a_mismatched_count_fails_and_names_both_numbers() {
        let dir = tree(&[
            ("tests/x.rs", TWO_TOKIO_TESTS),
            (
                "docs/a.md",
                &format!(
                    "**13 cases** {} drive it\n",
                    marker("tokio-tests", "tests/x.rs")
                ),
            ),
        ]);
        let error = dir_error(&dir, "13 is not 2");
        assert!(
            error.contains("docs/a.md:1")
                && error.contains("says 13")
                && error.contains("measures 2")
                && error.contains("grep -c"),
            "the message must name the line, both numbers and the command: {error}"
        );
    }

    /// **An unknown kind is a hard error, never a skip.** A gate that ignored
    /// what it did not understand would print `ok` for a marker nothing
    /// measured — a green that means less than it looks, which is the thing
    /// this gate exists to remove from the documentation.
    #[test]
    fn an_unknown_kind_fails_rather_than_being_skipped() {
        let dir = tree(&[(
            "docs/a.md",
            &format!("**7 things** {}\n", marker("lines-of-code", "src/lib.rs")),
        )]);
        let error = dir_error(&dir, "no measurer knows `lines-of-code`");
        assert!(
            error.contains("unknown count kind `lines-of-code`")
                && error.contains("tokio-tests")
                && error.contains("verify-gates"),
            "the message must name the kind and the closed vocabulary: {error}"
        );
    }

    /// A path that has gone takes the claim with it: nothing can confirm the
    /// number any more, so the gate says so rather than passing on an absence.
    #[test]
    fn a_marker_naming_a_path_that_does_not_exist_fails() {
        let dir = tree(&[(
            "docs/a.md",
            &format!("**27 cases** {}\n", marker("tokio-tests", "tests/gone.rs")),
        )]);
        let error = dir_error(&dir, "tests/gone.rs is not there");
        assert!(
            error.contains("`tests/gone.rs` cannot be read")
                && error.contains("nothing can confirm it"),
            "the message must name the path and what its absence costs: {error}"
        );
    }

    /// A directory that has gone fails the same way, through the same
    /// sentence — `dir-entries` and `files-with-suffix` do not read files.
    #[test]
    fn a_marker_naming_a_directory_that_does_not_exist_fails() {
        let dir = tree(&[(
            "docs/a.md",
            &format!("**6 of these** {}\n", marker("dir-entries", "docs/flows")),
        )]);
        let error = dir_error(&dir, "docs/flows is not there");
        assert!(error.contains("cannot be read as a directory"), "{error}");
    }

    /// A marker with no digits before it guards nothing. The message carries
    /// the measured value anyway, so the repair is one paste rather than a
    /// second invocation.
    #[test]
    fn a_marker_with_no_number_before_it_fails() {
        let dir = tree(&[
            ("tests/x.rs", TWO_TOKIO_TESTS),
            (
                "docs/a.md",
                &format!(
                    "Two cases {} drive it\n",
                    marker("tokio-tests", "tests/x.rs")
                ),
            ),
        ]);
        let error = dir_error(&dir, "`Two` is a word");
        assert!(
            error.contains("guards no number")
                && error.contains("a count spelled out in words cannot be checked")
                && error.contains("It measures 2 today"),
            "the message must explain the digits rule and give the measurement: {error}"
        );
    }

    /// Wrong arity is its own repair, so it is its own message.
    #[test]
    fn the_wrong_number_of_arguments_for_a_kind_fails() {
        let dir = tree(&[
            ("m/0001_a.sql", "-- a\n"),
            (
                "docs/a.md",
                &format!("There are 1 {}\n", marker("files-with-suffix", "m")),
            ),
        ]);
        let error = dir_error(&dir, "files-with-suffix needs a suffix too");
        assert!(
            error.contains("takes 2 argument(s)") && error.contains("was given 1"),
            "{error}"
        );
    }

    /// The same-line rule is the whole mechanism, so a marker that straddles a
    /// line break is refused rather than treated as prose.
    #[test]
    fn a_marker_with_no_closing_delimiter_on_its_line_fails() {
        let dir = tree(&[(
            "docs/a.md",
            "**2 cases** <!-- count:tokio-tests tests/x.rs\n-->\n",
        )]);
        let error = dir_error(&dir, "the marker does not close on its line");
        assert!(error.contains("with no `-->` on the same line"), "{error}");
    }

    /// **Zero markers is a failure.** The gate would otherwise be wired into
    /// `cargo xtask verify` and protecting nothing, which is a green that certifies
    /// an empty check — the documentation defect it exists to catch, committed
    /// by the gate itself.
    #[test]
    fn a_tree_with_no_marker_at_all_fails() {
        let dir = tree(&[("docs/a.md", "There are 48 migrations.\n")]);
        let error = dir_error(&dir, "nothing is annotated");
        assert!(
            error.contains("protecting nothing") && error.contains("1 markdown file(s)"),
            "{error}"
        );
    }

    // -- the reading rules ---------------------------------------------

    /// Digits inside markdown punctuation read as the number, because every
    /// number in this repository's prose is wrapped in something.
    #[test]
    fn digits_inside_markdown_punctuation_are_read_correctly() {
        assert_eq!(cited_number("**27**"), Some(27));
        assert_eq!(cited_number("`27`"), Some(27));
        assert_eq!(cited_number("(27) "), Some(27));
        assert_eq!(cited_number("~~13 cases~~ **27**, "), Some(27));
        assert_eq!(cited_number("no digits here"), None);
        assert_eq!(cited_number(""), None);
    }

    /// The *last* run, which is why the canonical placement is immediately
    /// after the number: a marker parked at the end of a line that ends in a
    /// date would guard the date.
    #[test]
    fn the_last_run_of_digits_wins_which_is_why_placement_matters() {
        assert_eq!(
            cited_number("**27 cases**, re-measured 2026-09-20"),
            Some(20)
        );
        assert_eq!(cited_number("**27 cases** "), Some(27));
    }

    /// Two markers on one line are two checks, not one.
    #[test]
    fn a_line_may_carry_more_than_one_marker() {
        let line = format!(
            "**2** {} and **3** {}",
            marker("tokio-tests", "a.rs"),
            marker("dir-entries", "d")
        );
        let scans = count_markers(&line);
        assert_eq!(
            scans,
            vec![
                MarkerScan::Marker(CountMarker {
                    line: 1,
                    kind: "tokio-tests".to_owned(),
                    args: vec!["a.rs".to_owned()],
                    cited: Some(2),
                }),
                MarkerScan::Marker(CountMarker {
                    line: 1,
                    kind: "dir-entries".to_owned(),
                    args: vec!["d".to_owned()],
                    cited: Some(3),
                }),
            ]
        );
    }

    /// `${VAR}` in a whole-line comment is an example, not a variable a
    /// deployment must supply — the difference between ten and eleven in
    /// `docs/flows/configuration.md`.
    #[test]
    fn a_commented_placeholder_is_not_an_environment_variable() {
        let refs = env_var_references(
            "# write every credential as a ${VAR} placeholder\n  # and a ${VAR} again\nkey: ${MTN_API_KEY}\nlower: ${not_upper}\n",
        );
        assert_eq!(refs.len(), 1, "{refs:?}");
        assert!(refs.contains("MTN_API_KEY"), "{refs:?}");
    }

    // -- scope ----------------------------------------------------------

    /// **A frozen dated record is not gated.** A number that was true the day
    /// it was written is correct in `docs/plans/` and in
    /// `docs/status/verification/`, and a gate that re-measured it would
    /// demand the archive be falsified to keep the build green. The second
    /// half of this test is what stops it from passing for the wrong reason:
    /// the identical line outside the archive fails.
    #[test]
    fn a_count_in_a_frozen_archive_is_ignored_and_the_same_line_elsewhere_is_not() {
        let stale = format!(
            "**13 cases** {} drove it\n",
            marker("tokio-tests", "tests/x.rs")
        );
        let dir = tree(&[
            ("tests/x.rs", TWO_TOKIO_TESTS),
            ("docs/plans/old.md", &stale),
            ("docs/status/verification/2026-09-11.md", &stale),
            (
                "docs/a.md",
                &format!(
                    "**2 cases** {} drive it\n",
                    marker("tokio-tests", "tests/x.rs")
                ),
            ),
        ]);
        verify_doc_counts(dir.path()).expect("the archives are frozen, the live page agrees");

        let dir = tree(&[("tests/x.rs", TWO_TOKIO_TESTS), ("docs/live.md", &stale)]);
        let error = dir_error(&dir, "the same line outside the archive is checked");
        assert!(error.contains("docs/live.md:1"), "{error}");
    }

    /// Nested checkouts and installed packages are somebody else's tree — the
    /// same trap [`cargo_manifests`] documents, where a filesystem walk found
    /// every other session's worktree.
    #[test]
    fn a_count_in_a_nested_checkout_or_a_package_tree_is_ignored() {
        let stale = format!("**13 cases** {}\n", marker("tokio-tests", "tests/x.rs"));
        let dir = tree(&[
            ("tests/x.rs", TWO_TOKIO_TESTS),
            (".claude/worktrees/other/docs/a.md", &stale),
            ("sdks/nodejs/node_modules/pkg/readme.md", &stale),
            ("target/doc/a.md", &stale),
            (
                "docs/a.md",
                &format!("**2 cases** {}\n", marker("tokio-tests", "tests/x.rs")),
            ),
        ]);
        verify_doc_counts(dir.path()).expect("only this tree's own documentation is read");
    }

    /// `verify_doc_counts`' error, for a case that must fail.
    fn dir_error(dir: &TempDir, why: &str) -> String {
        verify_doc_counts(dir.path()).expect_err(why)
    }

    /// **This repository's own documentation, not a fixture** — the gate is
    /// only worth having if it reads what `cargo xtask verify` reads, and this is the
    /// test that fails when a marker is added to a page and the number under
    /// it moves. It also pins the two rules that have no other home on the
    /// real tree: that at least one marker exists, and that the gate tally in
    /// `AGENTS.md`, `CLAUDE.md` and `docs/status.md` equals the `verify:`
    /// recipe's own list — the number this repository has got wrong more often
    /// than any other.
    #[test]
    fn the_repository_itself_passes() {
        let root = repo_root();
        verify_doc_counts(&root).expect("this repository's documented counts still measure");
        assert!(
            verify_gate_count(tasks::VERIFY_GATES).expect("the verify job lists gates")
                >= COUNT_KINDS.len(),
            "a sanity floor: this repository has more gates than this gate has measurers"
        );
    }
}

// ------------------------------------------------------- verify-mcp-parity --

/// The table `verify-mcp-parity` reads (ADR-0033 D8).
/// The folder of data files holding the table, one slice per file.
const MCP_PARITY_DOC: &str = "schemas/mcp-parity";
/// Where the MCP tools are declared.
const MCP_SCHEMA: &str = "schemas/vpay.cstack";
/// Where `/v1`'s route table is.
const V1_ROUTES_FILE: &str = "backends/crates/vpay-api/src/v1/mod.rs";

/// What a parity row says a `/v1` route is on MCP.
#[derive(Debug, Clone, PartialEq, Eq)]
enum McpAnswer {
    /// Served by this tool.
    Tool(String),
    /// Not served yet: a dated gap with a reason.
    Gap,
    /// Never to be served, with a reason.
    Excluded,
}

/// ADR-0033 D8: completeness is a gate, not a promise.
///
/// Two-directional, like `verify-status` and `verify-sdk-parity`:
///
/// - every `/v1` route `V1_ROUTES` mounts has exactly one row in
///   [`MCP_PARITY_DOC`], and every row names a route that is mounted;
/// - every row's answer is a tool the schema declares (`tool \`name\``), a
///   dated gap (`gap YYYY-MM-DD: reason`) or an exclusion
///   (`excluded: reason`), never an empty cell;
/// - every `@mcp(tool: "…")` in the schema is named by some row, so a tool
///   with no `/v1` counterpart cannot exist without the table saying so.
///
/// What it does **not** check: that a tool behaves like its route. That is
/// the integration suite's job (`backends/tests/integration/tests/mcp_merchant.rs`);
/// this gate makes a route nobody mapped, or a tool nobody listed, a red
/// build.
fn verify_mcp_parity(root: &Path) -> Result<(), String> {
    let read = |path: &str| {
        fs::read_to_string(root.join(path)).map_err(|e| format!("{path}: cannot read: {e}"))
    };
    let routes = v1_route_keys(&read(V1_ROUTES_FILE)?)?;
    let tools = mcp_tool_names(&read(MCP_SCHEMA)?);
    let mut rows = Vec::new();
    for (file, text) in read_data_folder(root, MCP_PARITY_DOC)? {
        rows.extend(mcp_parity_rows(&file, &text)?);
    }
    let problems = mcp_parity_problems(&routes, &tools, &rows);
    if !problems.is_empty() {
        return Err(format!(
            "verify-mcp-parity: {} problem(s) between {V1_ROUTES_FILE}, {MCP_SCHEMA} and \
             {MCP_PARITY_DOC}:\n  - {}",
            problems.len(),
            problems.join("\n  - ")
        ));
    }
    let served = rows
        .iter()
        .filter(|(_, answer)| matches!(answer, McpAnswer::Tool(_)))
        .count();
    let gaps = rows
        .iter()
        .filter(|(_, answer)| *answer == McpAnswer::Gap)
        .count();
    println!(
        "verify-mcp-parity: ok — {} /v1 route(s), each with one row in {MCP_PARITY_DOC}: {served} \
         served by a tool, {gaps} dated gap(s), {} excluded; all {} declared tool(s) named",
        routes.len(),
        rows.len() - served - gaps,
        tools.len()
    );
    Ok(())
}

/// `"METHOD /v1<path>"` for every method of every `V1Route` in the file's
/// `V1_ROUTES` table.
fn v1_route_keys(source: &str) -> Result<BTreeSet<String>, String> {
    let start = source
        .find("pub const V1_ROUTES: &[V1Route] = &[")
        .ok_or_else(|| format!("{V1_ROUTES_FILE}: no `pub const V1_ROUTES` table found"))?;
    let body = &source[start..];
    let end = body
        .find("\n];")
        .ok_or_else(|| format!("{V1_ROUTES_FILE}: `V1_ROUTES` has no closing `];`"))?;
    let body = &body[..end];
    let mut keys = BTreeSet::new();
    let mut path: Option<String> = None;
    for line in body.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("path: \"") {
            path = rest.split('"').next().map(str::to_owned);
        } else if let Some(rest) = line.strip_prefix("methods: &[") {
            let Some(current) = path.take() else {
                return Err(format!(
                    "{V1_ROUTES_FILE}: a `methods:` line with no `path:` before it"
                ));
            };
            for method in rest.trim_end_matches("],").split(',') {
                let method = method.trim().trim_matches('"');
                if !method.is_empty() {
                    keys.insert(format!("{method} /v1{current}"));
                }
            }
        }
    }
    if keys.is_empty() {
        return Err(format!("{V1_ROUTES_FILE}: `V1_ROUTES` parsed to no routes"));
    }
    Ok(keys)
}

/// Every `@mcp(tool: "<name>"` in the schema.
fn mcp_tool_names(schema: &str) -> BTreeSet<String> {
    schema
        .lines()
        .filter_map(|line| line.trim().strip_prefix("@mcp(tool: \""))
        .filter_map(|rest| rest.split('"').next())
        .map(str::to_owned)
        .collect()
}

/// The parity table's rows: a first cell that is a backticked
/// `METHOD /v1/...`, and the answer in the second.
fn mcp_parity_rows(file: &str, doc: &str) -> Result<Vec<(String, McpAnswer)>, String> {
    let mut rows = Vec::new();
    for (number, line) in doc.lines().enumerate() {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let [_, route, answer, ..] = cells.as_slice() else {
            continue;
        };
        let Some(route) = route
            .strip_prefix('`')
            .and_then(|route| route.strip_suffix('`'))
            .filter(|route| route.contains(" /v1"))
        else {
            continue;
        };
        let answer = parse_mcp_answer(answer)
            .map_err(|why| format!("{file}:{}: `{route}`: {why}", number + 1))?;
        rows.push((route.to_owned(), answer));
    }
    Ok(rows)
}

fn parse_mcp_answer(cell: &str) -> Result<McpAnswer, String> {
    if let Some(rest) = cell.strip_prefix("tool `") {
        let name = rest.split('`').next().unwrap_or_default();
        if name.is_empty() {
            return Err("`tool` names no tool".to_owned());
        }
        return Ok(McpAnswer::Tool(name.to_owned()));
    }
    if let Some(rest) = cell.strip_prefix("gap ") {
        let (date, reason) = rest
            .split_once(':')
            .ok_or("a gap is `gap YYYY-MM-DD: reason`")?;
        let date = date.trim();
        let dated = date.len() == 10
            && date.char_indices().all(|(i, c)| {
                if i == 4 || i == 7 {
                    c == '-'
                } else {
                    c.is_ascii_digit()
                }
            });
        if !dated {
            return Err(format!("a gap's date `{date}` is not YYYY-MM-DD"));
        }
        if reason.trim().is_empty() {
            return Err("a gap gives no reason".to_owned());
        }
        return Ok(McpAnswer::Gap);
    }
    if let Some(reason) = cell.strip_prefix("excluded:") {
        if reason.trim().is_empty() {
            return Err("an exclusion gives no reason".to_owned());
        }
        return Ok(McpAnswer::Excluded);
    }
    Err(format!(
        "`{cell}` is not `tool \\`name\\``, `gap YYYY-MM-DD: reason` or `excluded: reason`"
    ))
}

fn mcp_parity_problems(
    routes: &BTreeSet<String>,
    tools: &BTreeSet<String>,
    rows: &[(String, McpAnswer)],
) -> Vec<String> {
    let mut problems = Vec::new();
    let mut seen = BTreeSet::new();
    let mut named = BTreeSet::new();
    for (route, answer) in rows {
        if !seen.insert(route.clone()) {
            problems.push(format!("`{route}` has more than one row"));
        }
        if !routes.contains(route) {
            problems.push(format!(
                "`{route}` has a row but V1_ROUTES mounts no such route (stale or misspelled)"
            ));
        }
        if let McpAnswer::Tool(tool) = answer {
            if !tools.contains(tool) {
                problems.push(format!(
                    "`{route}` names tool `{tool}`, which {MCP_SCHEMA} does not declare"
                ));
            }
            named.insert(tool.clone());
        }
    }
    for route in routes.difference(&seen) {
        problems.push(format!(
            "`{route}` is mounted and has no row: map it to a tool, or date it as a gap"
        ));
    }
    for tool in tools.difference(&named) {
        problems.push(format!(
            "tool `{tool}` is declared and no row names it: add the route it serves"
        ));
    }
    problems
}

#[cfg(test)]
mod mcp_parity_tests {
    use super::*;

    const ROUTES: &str = r#"
pub const V1_ROUTES: &[V1Route] = &[
    V1Route {
        path: "/payment_intents",
        methods: &["POST", "GET"],
        mount: || post(x).get(y),
    },
    V1Route {
        path: "/payment_intents/{id}",
        methods: &["GET"],
        mount: || get(z),
    },
];
"#;

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn the_route_table_parses_to_one_key_per_method() {
        assert_eq!(
            v1_route_keys(ROUTES).expect("parses"),
            set(&[
                "GET /v1/payment_intents",
                "GET /v1/payment_intents/{id}",
                "POST /v1/payment_intents",
            ])
        );
    }

    #[test]
    fn a_complete_table_passes_and_each_direction_fails_on_its_own() {
        let routes = v1_route_keys(ROUTES).expect("parses");
        let tools = mcp_tool_names(
            "procedure a()\n  @mcp(tool: \"create_payment_intent\", description: \"x\")\n",
        );
        let doc = "| Route | MCP |\n| --- | --- |\n\
                   | `POST /v1/payment_intents` | tool `create_payment_intent` |\n\
                   | `GET /v1/payment_intents` | gap 2026-10-26: step 4 |\n\
                   | `GET /v1/payment_intents/{id}` | excluded: no reason needed? yes |\n";
        let rows = mcp_parity_rows("t.md", doc).expect("parses");
        assert!(mcp_parity_problems(&routes, &tools, &rows).is_empty());

        // A mounted route with no row.
        let short = mcp_parity_rows(
            "t.md",
            &doc.replace(
                "| `GET /v1/payment_intents` | gap 2026-10-26: step 4 |\n",
                "",
            ),
        )
        .expect("parses");
        let problems = mcp_parity_problems(&routes, &tools, &short);
        assert!(
            problems.iter().any(|p| p.contains("has no row")),
            "{problems:?}"
        );

        // A declared tool no row names.
        let more_tools =
            mcp_tool_names("  @mcp(tool: \"create_payment_intent\")\n  @mcp(tool: \"orphan\")\n");
        let problems = mcp_parity_problems(&routes, &more_tools, &rows);
        assert!(
            problems.iter().any(|p| p.contains("`orphan`")),
            "{problems:?}"
        );

        // A row naming an undeclared tool, and a row for an unmounted route.
        let bad = mcp_parity_rows(
            "t.md",
            "| `POST /v1/payment_intents` | tool `nope` |\n| `GET /v1/gone` | excluded: x |\n",
        )
        .expect("parses");
        let problems = mcp_parity_problems(&routes, &tools, &bad);
        assert!(
            problems.iter().any(|p| p.contains("does not declare")),
            "{problems:?}"
        );
        assert!(problems.iter().any(|p| p.contains("stale")), "{problems:?}");
    }

    #[test]
    fn an_undated_or_empty_answer_is_refused() {
        assert!(mcp_parity_rows("t.md", "| `GET /v1/x` | gap soon: later |\n").is_err());
        assert!(mcp_parity_rows("t.md", "| `GET /v1/x` | gap 2026-10-26: |\n").is_err());
        assert!(mcp_parity_rows("t.md", "| `GET /v1/x` | excluded: |\n").is_err());
        assert!(mcp_parity_rows("t.md", "| `GET /v1/x` | |\n").is_err());
    }
}

#[cfg(test)]
mod icons_tests {
    use super::*;
    use crate::signing_key_tests::TempDir;

    fn repo_with(files: &[(&str, &str)]) -> TempDir {
        let dir = TempDir::new("verify-icons");
        for (path, contents) in files {
            let full = dir.path().join(path);
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent).expect("the parent directory is creatable");
            }
            fs::write(&full, contents).expect("the file is writable");
        }
        for args in [["init", "-q"], ["add", "-A"]] {
            let status = std::process::Command::new("git")
                .args(args)
                .current_dir(dir.path())
                .status()
                .expect("git is on PATH");
            assert!(status.success(), "git {args:?} failed");
        }
        dir
    }

    fn rejects(files: &[(&str, &str)], needle: &str) {
        let repo = repo_with(files);
        let error = verify_icons(repo.path()).expect_err("an icon outside Feather");
        assert!(error.contains(needle), "{error}");
    }

    #[test]
    fn feather_only_passes() {
        let repo = repo_with(&[
            ("a/Glyphs.kt", "val v = ImageVector.Builder(name = \"x\")\n"),
            ("a/Screen.kt", "Glyph(\"check\", 20.dp, color)\n"),
            ("a/View.swift", "Image(uiImage: logo)\n"),
            (
                "web/package.json",
                "{ \"dependencies\": { \"feather-icons\": \"4.29.2\" } }\n",
            ),
            ("web/icons.tsx", "export const X = () => <svg />;\n"),
        ]);
        assert!(verify_icons(repo.path()).is_ok());
    }

    #[test]
    fn a_material_icon_in_kotlin_fails() {
        rejects(
            &[("a/S.kt", "import androidx.compose.material.icons.Icons\n")],
            "Material icon",
        );
        rejects(
            &[("a/S.kt", "Icon(Icons.Default.Check, null)\n")],
            "`Icons.`",
        );
        rejects(
            &[(
                "a/b.gradle.kts",
                "implementation(\"androidx.compose.material:material-icons-core\")\n",
            )],
            "Material icon",
        );
    }

    #[test]
    fn a_second_glyph_file_fails() {
        rejects(
            &[("a/Other.kt", "ImageVector.Builder(name = \"x\")\n")],
            "only glyph file",
        );
        rejects(
            &[("a/res/drawable/ic.xml", "<vector/>\n")],
            "vector drawable",
        );
        let repo = repo_with(&[("a/res/drawable/bg.xml", "<layer-list/>\n")]);
        assert!(verify_icons(repo.path()).is_ok());
    }

    #[test]
    fn a_material_or_cupertino_icon_in_dart_fails() {
        rejects(
            &[("p/a.dart", "Icon(Icons.check_circle_outline)\n")],
            "`Icons.`",
        );
        rejects(
            &[("p/a.dart", "const Icon(CupertinoIcons.back)\n")],
            "CupertinoIcons",
        );
        let repo = repo_with(&[
            (
                "p/a.dart",
                "Icon(FeatherIcons.checkCircle)\n// Icons.check in a comment\n",
            ),
            ("p/b.dart", "final x = MyIcons.a;\n"),
        ]);
        assert!(verify_icons(repo.path()).is_ok());
    }

    #[test]
    fn an_sf_symbol_fails() {
        rejects(
            &[("a/V.swift", "Image(systemName: \"lock\")\n")],
            "SF Symbol",
        );
    }

    #[test]
    fn another_icon_package_or_inline_svg_fails() {
        rejects(
            &[(
                "w/package.json",
                "{ \"dependencies\": {\n \"lucide-react\": \"^1\" } }\n",
            )],
            "lucide",
        );
        rejects(
            &[("w/a.tsx", "import { X } from \"react-icons/fi\";\n")],
            "react-icons",
        );
        rejects(
            &[("w/a.tsx", "const a = <svg viewBox=\"0 0 24 24\" />;\n")],
            "inline `<svg`",
        );
    }

    #[test]
    fn comments_and_docs_are_not_code() {
        let repo = repo_with(&[
            ("a/Glyphs.kt", " * not `androidx.compose.material.icons`\n"),
            ("docs/x.md", "Image(systemName: \"lock\")\n"),
        ]);
        assert!(verify_icons(repo.path()).is_ok());
    }
}

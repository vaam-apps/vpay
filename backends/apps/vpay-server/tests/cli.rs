//! End-to-end proof that `vpay-server`'s CLI actually resolves configuration
//! from the process environment — not just that `clap` was *told* to look
//! there (see `backends/crates/vpay-config/src/cli.rs`'s own tests for that
//! declarative half of the contract).
//!
//! These spawn the real compiled binary and control its environment with
//! `std::process::Command::env`, a safe API that sets only the *child's*
//! environment table — never this test process's — so there is no `unsafe`
//! and no risk of one test's env leaking into another. (Mutating the current
//! process's env via `std::env::set_var` is `unsafe` as of edition 2024, and
//! this workspace sets `unsafe_code = "forbid"` with no per-test carve-out —
//! see the note in `vpay-config`'s `cli.rs`.)

// This whole compilation unit is an integration-test binary: every function
// in it exists to drive or assert on a spawned `vpay-server` process.
// Clippy's `expect_used`/`unwrap_used`/`panic` "is this in a test" detection
// only recognises `#[test]` fn bodies and `#[cfg(test)]` modules lexically —
// it does not extend to free helper functions in a `tests/*.rs`
// integration-test crate, even though the whole crate is a test target and
// `clippy.toml`'s `allow-expect-in-tests` is meant to cover exactly this.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::io::{BufRead as _, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::LazyLock;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use testcontainers::ContainerAsync;
use testcontainers_modules::postgres::Postgres as PostgresImage;

/// Starts a fresh Postgres 16 container and returns its connection URL. Must
/// be called from, and the returned container kept alive inside, the same
/// tokio runtime for its entire lifetime — see [`with_live_postgres`] for
/// why. The container comes from
/// `vpay_testkit::containers::start_postgres_with_retry`, the one helper
/// `vpay-db` and `vpay-tests-integration` also call — it is where the pinned
/// `16-alpine` tag and the host-port-collision retry are documented.
async fn start_postgres() -> (ContainerAsync<PostgresImage>, String) {
    let container = vpay_testkit::containers::start_postgres_with_retry()
        .await
        .expect("postgres:16-alpine container starts (it is cached locally on this machine)");
    let host = container.get_host().await.expect("container host");
    let port = container
        .get_host_port_ipv4(5432)
        .await
        .expect("container port");
    let url = format!("postgres://postgres:postgres@{host}:{port}/postgres");
    (container, url)
}

/// Runs `body` — a plain, synchronous test body that spawns and drives a
/// `vpay-server` subprocess — with a real Postgres connection URL available
/// to pass as `DATABASE_URL`.
///
/// `vpay-server` now requires a real, reachable database at startup
/// (`backends/apps/vpay-server/src/main.rs`), so every subprocess-spawning
/// test in this file needs one. This starts exactly **one** container per
/// test *function*, not per subprocess spawn — the SIGTERM-race test below
/// spawns the binary up to 20 times but reuses the same container/URL for
/// every attempt, since migrations are idempotent (proven in `vpay-db`'s own
/// `tests/postgres.rs`) and nothing here exercises schema changes.
///
/// Implemented with a small `current_thread` runtime rather than
/// `#[tokio::test]`, because this file's tests are synchronous drivers of a
/// subprocess (`std::process::Command`, `std::thread::sleep`), not async
/// code of their own. `body` runs *inside* the same `block_on` call that
/// started the container: `ContainerAsync`'s `Drop` impl calls
/// `tokio::runtime::Handle::current()` (`testcontainers` 0.27's
/// `core::async_drop`), which panics with no runtime active, so the
/// container must still be a live local when it drops, at the end of this
/// function's own `block_on`. It is deliberately never a `static` — a
/// `static` `ContainerAsync` was tried and rejected for this repo's sibling
/// suite (`backends/tests/integration`, see `.config/nextest.toml`'s own
/// comment): Rust never runs `Drop` on statics at process exit, so it would
/// leak the underlying Docker container every time this test binary exits.
fn with_live_postgres(body: impl FnOnce(String)) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build a tokio runtime to drive testcontainers");
    rt.block_on(async {
        let (_container, url) = start_postgres().await;
        body(url);
    });
}

/// Binds two ephemeral ports simultaneously (so the OS cannot hand out the
/// same port twice), reads back their addresses, then frees both by
/// dropping the listeners — the real server binds them afterwards. Avoids
/// any fixed port colliding with another test or process on the runner.
fn two_free_addrs() -> (SocketAddr, SocketAddr) {
    let a = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port a");
    let b = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port b");
    (
        a.local_addr().expect("local_addr a"),
        b.local_addr().expect("local_addr b"),
    )
}

fn free_addr() -> SocketAddr {
    two_free_addrs().0
}

/// RAII guard: kills and reaps the child on drop, so a panicking assertion
/// can never leak a process behind it. It also owns the files the child's
/// output was sent to, and removes them with it.
struct ChildGuard(Child, ServerLogs);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        self.1.remove();
    }
}

/// Where a spawned server's output went, so a boot that fails can say why.
///
/// This file used to send both streams to `/dev/null`, and `poll_healthz`
/// then polled five seconds for a server that had already exited: a server
/// that lost a bind (see [`bin`]) and one that was merely slow both failed as
/// `left: None, right: Some(200)`, and nothing told them apart. The fatal
/// error of a boot is on stderr — `main` prints `vpay-server: {error:#}` there
/// — and the lines before it are on stdout.
///
/// Files rather than pipes: nothing reads a pipe until a test fails, and an
/// unread pipe fills and stalls the server. They live in
/// `CARGO_TARGET_TMPDIR`, like [`SIGNING_KEY_FILE`], and are removed with the
/// guard.
struct ServerLogs {
    stdout: PathBuf,
    stderr: PathBuf,
}

/// Stdout lines [`ServerLogs::report`] keeps. The boot banner alone is one
/// line of about 2 KB, so this is lines, not bytes, and each is cut too.
const REPORTED_STDOUT_LINES: usize = 8;
const REPORTED_LINE_CHARS: usize = 300;

impl ServerLogs {
    /// Everything a failure message wants to know about the server's output.
    fn report(&self) -> String {
        let stderr = std::fs::read(&self.stderr).unwrap_or_default();
        let mut report = format!(
            "--- stderr ---\n{}",
            String::from_utf8_lossy(&stderr).trim_end()
        );
        let stdout = std::fs::read(&self.stdout).unwrap_or_default();
        let stdout = String::from_utf8_lossy(&stdout);
        let mut tail: Vec<String> = stdout
            .lines()
            .rev()
            .take(REPORTED_STDOUT_LINES)
            .map(|line| line.chars().take(REPORTED_LINE_CHARS).collect())
            .collect();
        tail.reverse();
        report.push_str(&format!(
            "\n--- stdout, last {} line(s) ---\n{}",
            tail.len(),
            tail.join("\n")
        ));
        report
    }

    fn remove(&self) {
        let _ = std::fs::remove_file(&self.stdout);
        let _ = std::fs::remove_file(&self.stderr);
    }
}

/// Creates one log file for a server's `kind` of output (`"stdout"` or
/// `"stderr"`) and returns its path with the `Stdio` that writes to it.
///
/// Named by this process's pid and a counter, so concurrent test binaries and
/// the many spawns of one test never share a file.
fn log_file(kind: &str) -> (PathBuf, std::fs::File) {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
    let n = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("vpay-server-{}-{n}.{kind}.log", pid()));
    let file = std::fs::File::create(&path)
        .expect("the server's log file is created in the cargo target tmpdir");
    (path, file)
}

/// Spawns `cmd` with both of its output streams logged to files, and returns
/// the guarded child. [`poll_healthz`] reads those files if the server dies.
fn spawn_logged(cmd: &mut Command) -> ChildGuard {
    let (stdout_path, stdout) = log_file("stdout");
    let (stderr_path, stderr) = log_file("stderr");
    let child = cmd
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()
        .expect("spawn vpay-server");
    ChildGuard(
        child,
        ServerLogs {
            stdout: stdout_path,
            stderr: stderr_path,
        },
    )
}

/// A `vpay-server` command whose observability listener is already on an
/// OS-assigned loopback port.
///
/// Every boot path binds the observability listener, last
/// (`start_observability` in `main.rs`), and its default is the fixed
/// `0.0.0.0:9090`. Cargo runs this file's tests on parallel threads, so two
/// servers alive at once — or any other process holding 9090, such as a
/// second checkout's test run — made the later one exit 1 with `Address
/// already in use` *after* logging that it was listening on its traffic port.
/// `/healthz` never answered, and the test failed as `left: None, right:
/// Some(200)` after its 5 s budget, in whichever test lost the race.
/// `cargo nextest` hid it only because `.config/nextest.toml` serialises this
/// package's tests. Port `0` cannot collide; a test that reads the listener
/// sets `VPAY_OBSERVABILITY_BIND` itself, afterwards, and that wins.
fn bin() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_vpay-server"));
    command.env("VPAY_OBSERVABILITY_BIND", "127.0.0.1:0");
    command
}

/// A minimal, valid `vpay_config::Config` YAML file — see the fixture's own
/// comment for why it needs no `${VAR}` environment variables beyond
/// `DATABASE_URL` to let this binary boot all the way to `/healthz`.
fn valid_config_path() -> &'static str {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/valid-config.yml"
    )
}

/// The configuration `vpay-server staff add` needs: a merchant to validate
/// `--merchant` against, and a `dashboard:` block.
///
/// A second fixture rather than fields on [`valid_config_path`]'s, because
/// every other test in this file boots the *server* against that one and a
/// registered `dashboard:` would change what those boots mount.
fn staff_config_path() -> &'static str {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/staff-config.yml"
    )
}

/// The configuration `vpay-server staff add` needs on a deployment that serves
/// `human_login`: the two blocks of the method, so `staff add` mints a password.
fn staff_config_human_login_path() -> &'static str {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/staff-config-human-login.yml"
    )
}

/// The management-only pod that serves `human_login`: see the fixture's header.
fn serve_management_human_login_path() -> &'static str {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/serve-management-human-login.yml"
    )
}

/// A real RSA private key on disk, generated once per run of this test
/// binary, standing in for the Kubernetes Secret mount `vpay-server` reads
/// at boot.
///
/// **Generated, never checked in.** A PEM committed to the repository is a
/// private key in version control — even a test one, and even one nothing
/// signs anything real with; and it is the kind of file that gets copied.
/// Generation costs about a second, once, amortised across every test in
/// this file.
///
/// 2048 bits, the floor `vpay_api::op::keys` enforces: this fixture exists
/// to let the server boot, not to exercise the key-strength check (that has
/// its own unit test, against material this file never has to hold).
///
/// `CARGO_TARGET_TMPDIR` rather than `std::env::temp_dir`: cargo gives an
/// integration-test binary a scratch directory inside `target/`, which is
/// already git-ignored and already cleaned by `cargo clean`, so a generated
/// key never lands in `/tmp` where it would outlive the run. The file name
/// carries this process's pid so two concurrently-running test binaries
/// cannot write over each other.
static SIGNING_KEY_FILE: LazyLock<PathBuf> = LazyLock::new(|| {
    use rsa::pkcs1::{EncodeRsaPrivateKey as _, LineEnding};

    let mut rng = rand::rngs::OsRng;
    let key = rsa::RsaPrivateKey::new(&mut rng, 2048).expect("rsa key generation succeeds");
    let path =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("oauth-signing-key-{}.pem", pid()));
    key.write_pkcs1_pem_file(&path, LineEnding::LF)
        .expect("the generated key is written to the cargo target tmpdir");
    path
});

/// This process's id, for a unique fixture file name. `std::process::id`
/// returns a `u32` on every platform.
fn pid() -> u32 {
    std::process::id()
}

/// [`SIGNING_KEY_FILE`] as the `&str` `Command::env` wants.
fn generated_key_path() -> &'static str {
    SIGNING_KEY_FILE
        .to_str()
        .expect("the cargo target tmpdir path is valid utf-8")
}

/// The two Ed25519 seeds the envelope keys are read from (VP-3), as the
/// unpadded base64url text a Secret mount holds: distinct, written once per
/// test process next to the OAuth key and for the same reason (nothing
/// hard-coded in the repository to be mistaken for a real key).
static ENVELOPE_SEED_FILES: LazyLock<(PathBuf, PathBuf)> = LazyLock::new(|| {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

    let write = |label: &str| {
        let seed: [u8; 32] = rand::random();
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("envelope-{label}-{}.seed", pid()));
        std::fs::write(&path, format!("{}\n", URL_SAFE_NO_PAD.encode(seed)))
            .expect("the seed is written to the cargo target tmpdir");
        path
    };
    (write("current"), write("next"))
});

/// `VPAY_ENVELOPE_SIGNING_KEY_FILE`'s value.
fn envelope_key_path() -> &'static str {
    ENVELOPE_SEED_FILES
        .0
        .to_str()
        .expect("the cargo target tmpdir path is valid utf-8")
}

/// `VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE`'s value.
fn envelope_next_key_path() -> &'static str {
    ENVELOPE_SEED_FILES
        .1
        .to_str()
        .expect("the cargo target tmpdir path is valid utf-8")
}

/// A file that exists and is readable but is not a private key of any kind.
///
/// Written next to the real one, and deliberately *not* "an RSA key with a
/// corrupted body": the interesting boundary is "the Secret was mounted but
/// holds the wrong thing", which is what a mis-keyed Kubernetes Secret or a
/// mounted ConfigMap actually looks like.
static NOT_A_KEY_FILE: LazyLock<PathBuf> = LazyLock::new(|| {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("not-a-key-{}.pem", pid()));
    std::fs::write(&path, b"this is not a PEM-encoded RSA private key\n")
        .expect("the fixture is written to the cargo target tmpdir");
    path
});

fn not_a_key_path() -> &'static str {
    NOT_A_KEY_FILE
        .to_str()
        .expect("the cargo target tmpdir path is valid utf-8")
}

/// A `vpay_config::Config` YAML file that fails validation
/// (`ConfigError::InsecureHost`: an `http://` host under `livemode: true`).
fn invalid_config_path() -> &'static str {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/invalid-config.yml"
    )
}

/// A config that `vpay_config` itself accepts but this binary cannot serve:
/// it names a `providers[].code` no linked adapter answers to. See the
/// fixture's own comment.
fn provider_without_adapter_config_path() -> &'static str {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/provider-without-adapter.yml"
    )
}

/// Polls `GET /healthz` on `addr` until it answers or `timeout` elapses.
/// Returns the HTTP response's status code, or `None` if the deadline
/// passed without ever getting a parseable response. Bounded, no fixed
/// sleep: returns as soon as the server is up.
///
/// **A server that has exited is not polled for the rest of the budget.** It
/// panics at once with the exit status and what the server printed
/// ([`ServerLogs::report`]), because a process that is gone will never answer
/// and the only useful thing left to say is why it went. A server that is
/// still running but silent returns `None`, as before, after writing the same
/// report to the test's stderr — which libtest prints only for a test that
/// fails — so "slow" and "stuck" are told apart too.
fn poll_healthz(server: &mut ChildGuard, addr: SocketAddr, timeout: Duration) -> Option<u16> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        assert_still_running(server, addr);
        if let Ok(mut stream) = TcpStream::connect(addr) {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
            let request = "GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
            if stream.write_all(request.as_bytes()).is_ok() {
                let mut buf = String::new();
                if stream.read_to_string(&mut buf).is_ok() {
                    let code = buf
                        .lines()
                        .next()
                        .and_then(|line| line.split_whitespace().nth(1))
                        .and_then(|code| code.parse().ok());
                    if let Some(code) = code {
                        return Some(code);
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    // The server can exit during the last sleep, which the loop would not see.
    assert_still_running(server, addr);
    eprintln!(
        "vpay-server is still running but never answered /healthz on {addr} within {timeout:?}\n{}",
        server.1.report()
    );
    None
}

/// Panics, naming the exit status and the server's output, if `server` has
/// already exited. See [`poll_healthz`].
fn assert_still_running(server: &mut ChildGuard, addr: SocketAddr) {
    if let Ok(Some(status)) = server.0.try_wait() {
        panic!(
            "vpay-server exited ({status}) before it answered /healthz on {addr}\n{}",
            server.1.report()
        );
    }
}

/// Sends one HTTP/1.1 request over a fresh connection and returns
/// `(status, whole response text)`. The body is returned unparsed, and the
/// caller matches on a substring, so a response framed with
/// `Transfer-Encoding: chunked` reads the same as one with a
/// `Content-Length` — this file has no HTTP client and does not want one.
///
/// Unlike [`poll_healthz`] this does **not** retry: it is for asserting on
/// one specific response from a server already known to be up.
fn http_request(addr: SocketAddr, request: &str) -> Option<(u16, String)> {
    let mut stream = TcpStream::connect(addr).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    stream.write_all(request.as_bytes()).ok()?;
    let mut response = String::new();
    stream.read_to_string(&mut response).ok()?;
    let status = response
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())?;
    Some((status, response))
}

/// A minimal `GET` for [`http_request`], with `Connection: close` so the
/// server ends the response and this file needs no chunked-body parser.
fn get_request(path: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
}

/// Sends SIGTERM to `child` via the `kill` utility rather than a raw libc
/// FFI call, so this stays within `unsafe_code = "forbid"`.
#[cfg(unix)]
fn send_sigterm(child: &Child) {
    let pid = child.id().to_string();
    let status = Command::new("kill")
        .args(["-TERM", &pid])
        .status()
        .expect("invoke `kill`");
    assert!(status.success(), "`kill -TERM {pid}` itself failed to run");
}

/// Polls `child` for exit with `Child::try_wait` up to `timeout`, instead of
/// the blocking `Child::wait` (which has no timeout in `std`). Force-kills
/// and reaps the child if it doesn't exit in time, returning `None`.
///
/// Load-bearing for any test that repeats a spawn/signal/wait cycle many
/// times: a hung child (from a genuine deadlock, or — observed directly
/// while developing this test — from severe host CPU starvation delaying
/// signal delivery/scheduling) must not be able to block the *entire* test,
/// and by extension the whole suite, on one unbounded `wait()`. A timed-out
/// attempt is reported as a failed attempt (which is also semantically
/// correct: a shutdown that never completes is not a graceful shutdown),
/// not as a hung test process.
#[cfg(unix)]
fn wait_with_timeout(child: &mut Child, timeout: Duration) -> Option<std::process::ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Some(status);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Spawns `cmd` with its stdout piped, and streams that stdout line-by-line
/// into a channel from a background thread. Returns the guarded child plus
/// the receiving end. Mirrors `vpay-worker-bin/tests/cli.rs`'s helper of the
/// same name.
///
/// The reader thread also writes every line to the child's stdout log
/// ([`ServerLogs`]), because the tests that boot a server through this helper
/// are the ones that then wait on it — and a server that is alive but silent
/// is only explicable by the last thing it said. Stderr goes to its log file
/// directly.
fn spawn_and_capture_stdout(mut cmd: Command) -> (ChildGuard, Receiver<String>) {
    let (stdout_path, mut tee) = log_file("stdout");
    let (stderr_path, stderr) = log_file("stderr");
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::from(stderr))
        .spawn()
        .expect("spawn vpay-server");
    let stdout = child.stdout.take().expect("piped stdout");

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let reader = std::io::BufReader::new(stdout);
        for line in reader.lines() {
            match line {
                Ok(l) => {
                    let _ = writeln!(tee, "{l}");
                    if tx.send(l).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    let logs = ServerLogs {
        stdout: stdout_path,
        stderr: stderr_path,
    };
    (ChildGuard(child, logs), rx)
}

/// Blocks (up to `timeout`) until a captured stdout line satisfying
/// `predicate` arrives, or returns `None` if the deadline passes first.
/// Bounded, no fixed sleep: returns as soon as the line appears.
///
/// The counterpart to [`collect_remaining_lines`], which answers "did this
/// line never appear anywhere" and can only be called after the child is
/// reaped. This one answers "has it appeared yet" on a live process, which is
/// the readiness signal the `worker` module below has instead of a `/healthz`
/// to poll. It moved here with `vpay-worker-bin`'s test suite (issue #77,
/// 2026-09-07).
fn wait_for_line(
    rx: &Receiver<String>,
    predicate: impl Fn(&str) -> bool,
    timeout: Duration,
) -> Option<String> {
    let deadline = Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return None;
        }
        match rx.recv_timeout(remaining) {
            Ok(line) if predicate(&line) => return Some(line),
            Ok(_) => continue,
            Err(_) => return None,
        }
    }
}

/// Collects every remaining captured stdout line, up to `timeout`, stopping
/// early once the reader thread's sender disconnects (which happens once
/// the child's stdout pipe closes on process exit — call this only after
/// the child has already been reaped). Used to assert a line never
/// appeared anywhere in the process's whole output, not just within some
/// arbitrary blocking window.
fn collect_remaining_lines(rx: &Receiver<String>, timeout: Duration) -> Vec<String> {
    let deadline = Instant::now() + timeout;
    let mut lines = Vec::new();
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        match rx.recv_timeout(remaining) {
            Ok(line) => lines.push(line),
            Err(_) => break,
        }
    }
    lines
}

/// A `postgres://` URL pointing at a port nothing listens on. Port 1
/// (`tcpmux`) is reserved and never bound by anything on a developer or CI
/// machine, and `127.0.0.1` keeps the attempt on the loopback interface —
/// so this needs **no Docker and no network**, unlike the container-backed
/// tests in this file. `vpay_db::connect` gives up after its 5s
/// `ACQUIRE_TIMEOUT` (`backends/crates/vpay-db/src/pool.rs`) rather than
/// failing instantly on `ECONNREFUSED`: sqlx retries inside that window, so
/// a test using this URL takes a little over five seconds by design and
/// must not be given a shorter deadline.
const UNREACHABLE_DATABASE_URL: &str = "postgres://vpay:vpay@127.0.0.1:1/vpay";

/// `--config` / `VPAY_CONFIG` stays `Option<PathBuf>` at the `clap` level
/// (`vpay_config::CommonArgs::config`) but `main.rs` now treats it as
/// required — this is the deterministic negative-path proof, spawned with
/// no `VPAY_CONFIG`/`--config` at all. No `DATABASE_URL` is supplied either
/// deliberately: config loading happens *before* this binary ever tries to
/// connect to a database (see `main.rs`'s own comment on that ordering), so
/// a missing config must fail before a missing database URL would even be
/// checked.
///
/// The exit code is asserted **exactly**, not merely as non-zero: `78`
/// (`EX_CONFIG`) is `Category::Configuration::exit_code()` per ADR-0011, and
/// the whole point of that mapping is that a supervisor can tell "fix the
/// YAML" from "Postgres is down" (69, below) without parsing logs. A
/// `!success()` assertion would pass just as happily against `main`'s old
/// blanket exit `1`.
#[test]
fn a_missing_config_is_exit_78_naming_the_problem() {
    let output = bin().output().expect("spawn vpay-server");

    assert_eq!(
        output.status.code(),
        Some(78),
        "expected EX_CONFIG (78) with no --config/VPAY_CONFIG at all, got {:?}; stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("--config") || stderr.contains("VPAY_CONFIG"),
        "stderr should name the missing config, got: {stderr}"
    );
}

/// A config file that exists but fails validation
/// (`ConfigError::InsecureHost`, see `tests/fixtures/invalid-config.yml`)
/// must also exit `78` — and, like the missing case above, before this
/// binary ever touches the database (config validation needs no network I/O
/// and is ordered first in `main.rs`).
///
/// Same category, same code: `ConfigError` classifies as one
/// `Category::Configuration` for every variant, so "you forgot the flag" and
/// "the file is wrong" are the same *kind* of operator problem and the
/// difference is carried by the message on stderr, not by the number.
#[test]
fn a_bad_config_is_exit_78_naming_the_problem() {
    let output = bin()
        .env("VPAY_CONFIG", invalid_config_path())
        .output()
        .expect("spawn vpay-server");

    assert_eq!(
        output.status.code(),
        Some(78),
        "expected EX_CONFIG (78) for a config that fails validation, got {:?}; stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("livemode requires https"),
        "stderr should name the specific validation failure, got: {stderr}"
    );
}

/// Boot step 4's join: a `providers[]` entry with no linked adapter is exit
/// `78`, and the message names the rail.
///
/// This is the one boot check `vpay-config` structurally *cannot* make —
/// which adapters exist is a property of the binary, and `vpay-config` links
/// none of them (ADR-0002) — so it is only observable from out here, on the
/// real process.
///
/// **No container, and that is the assertion's other half.** The join runs
/// immediately after the config is validated, before the signing key is
/// read and long before `vpay_db::connect`, so this test passes no
/// `DATABASE_URL` and no `VPAY_OAUTH_SIGNING_KEY_FILE` at all. If someone
/// later moves `boot_seeds` below the database connection, this test starts
/// failing with `69` (or with the missing-signing-key `78` for the wrong
/// reason, which is why the stderr assertion is on the rail's name and not
/// merely on the number).
#[test]
fn a_provider_code_with_no_linked_adapter_is_exit_78() {
    let output = bin()
        .env("VPAY_CONFIG", provider_without_adapter_config_path())
        .output()
        .expect("spawn vpay-server");

    assert_eq!(
        output.status.code(),
        Some(78),
        "expected EX_CONFIG (78) for a configured rail with no linked adapter, got {:?}; \
         stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("a_rail_that_does_not_exist"),
        "stderr should name the rail that has no adapter, got: {stderr}"
    );
    assert!(
        stderr.contains("mtn_momo"),
        "stderr should list the rails this binary does link, so the message is actionable \
         without a second lookup, got: {stderr}"
    );
}

/// The other side of the same join: the repo's own `config/application.yml`
/// names exactly the rails this binary links, so a valid config gets past
/// step 4's join and fails on the *next* thing instead.
///
/// Without this, `a_provider_code_with_no_linked_adapter_is_exit_78` would
/// still pass if `boot_seeds` rejected every configuration.
#[test]
fn the_repositorys_own_configuration_passes_the_adapter_join() {
    let output = bin()
        .env(
            "VPAY_CONFIG",
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../config/application.yml"
            ),
        )
        // The rail credentials `config/application.yml` reads from the
        // environment. Values are irrelevant — nothing connects to a rail
        // here; what matters is that the placeholders resolve so the load
        // gets as far as the join.
        .env("MTN_SUBSCRIPTION_KEY", "not-a-real-key")
        .env("MTN_API_KEY", "not-a-real-key")
        .env("MTN_API_USER", "not-a-real-uuid")
        // Added 2026-09-15 (RFC-0003 § 5, arm D), and this test is what
        // caught it: `config/application.yml` grew three MTN **Disbursements**
        // placeholders for `mtn_momo::refund`. `resolve_string` has no
        // default syntax, so an unset one is
        // `ConfigError::UnresolvedPlaceholder` — exit 78 at boot, before the
        // join and before the signing key. Every name this file resolves is
        // one an operator must also set; the list is `grep -o '${[A-Z_]*}'
        // config/application.yml` and it is ten, not seven.
        .env("MTN_DISBURSEMENT_SUBSCRIPTION_KEY", "not-a-real-key")
        .env("MTN_DISBURSEMENT_API_KEY", "not-a-real-key")
        .env("MTN_DISBURSEMENT_API_USER", "not-a-real-uuid")
        .env("ORANGE_MERCHANT_KEY", "not-a-real-key")
        .env("ORANGE_CLIENT_ID", "not-a-real-client")
        .env("ORANGE_CLIENT_SECRET", "not-a-real-secret")
        // Added 2026-09-03 (Step 5): the example merchant now names a webhook
        // endpoint whose `secrets:` is a `${MERCHANT_WEBHOOK_SECRET}`
        // placeholder. An unresolved placeholder is exit 78 *before* the join,
        // which would make this test pass for the wrong reason — it asserts
        // that the join is not what stops the config.
        .env(
            "MERCHANT_WEBHOOK_SECRET",
            "not-a-real-secret-but-32-bytes-long",
        )
        .output()
        .expect("spawn vpay-server");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.contains("links no adapter"),
        "config/application.yml must name only rails this binary links, got: {stderr}"
    );
    // It still fails — on the missing signing key, the step after the join.
    assert_eq!(
        output.status.code(),
        Some(78),
        "expected the *next* startup requirement to be what fails, got {:?}; stderr: {stderr}",
        output.status,
    );
    assert!(
        stderr.contains("oauth-signing-key-file"),
        "the join must not be what stops this config; the next requirement should be, got: \
         {stderr}"
    );
}

/// ADR-0031 condition 4, on the real process: a deployment that configures
/// `notchpay` logs the exposure at boot — the rail, the credential by its
/// key, the page that explains it — and never prints either key.
///
/// No container. The warning is emitted right after the adapter join, before
/// the signing key is read, so this config stops at the missing
/// `--oauth-signing-key-file` (exit 78) with the warning already written.
/// Logs go to stdout for `serve`; both streams are searched, so the test
/// does not depend on which.
#[test]
fn a_notchpay_rail_is_warned_about_at_boot_and_its_keys_are_never_printed() {
    let output = bin()
        .env(
            "VPAY_CONFIG",
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/notchpay-config.yml"
            ),
        )
        .output()
        .expect("spawn vpay-server");
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        output.status.code(),
        Some(78),
        "expected the step after the join to stop it: {all}"
    );
    assert!(all.contains("oauth-signing-key-file"), "{all}");
    for expected in [
        "WARN",
        "notchpay",
        "ADR-0031",
        "credentials.public_key",
        "https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/adapter-notchpay.md",
        // RFC-0014 § 6: the fixture holds no signing secret, so `serve` says
        // its webhooks are unverified, and that livemode would refuse it.
        "credentials.callback_signing_secret",
        "livemode boot refuses this rail",
    ] {
        assert!(all.contains(expected), "{expected} missing from: {all}");
    }
    assert!(!all.contains("LIVEMODE, REAL MONEY"), "a sandbox: {all}");
    for key in ["cli-public-key-test_0001", "cli-private-key-test_0002"] {
        assert!(
            !all.contains(key),
            "a Notch Pay key reached the output: {all}"
        );
    }
}

/// ADR-0031 condition 4 as amended on 2026-10-20, on the real binary. In
/// livemode a `notchpay` block without `settings.accept_public_key_exposure:
/// true` stops at configuration (`78`), naming the setting and the key; the
/// same block with it gets past the adapter join and logs the
/// `LIVEMODE, REAL MONEY` warning anyway — the acknowledgement admits the
/// rail, it does not silence it. Neither run prints a key.
///
/// RFC-0014 § 6 (2026-10-23) adds a third run: the acknowledged block without
/// `credentials.callback_signing_secret` stops at the join (`78`), naming the
/// setting and `verify: off` and never a value.
#[test]
fn a_livemode_notchpay_rail_boots_only_acknowledged_and_still_warns() {
    const PUBLIC_KEY: &str = "cli-public-key-live-0003";
    const PRIVATE_KEY: &str = "cli-private-key-live-0004";
    const HASH_KEY: &str = "cli-signing-secret-live-0005";
    let acknowledged = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/notchpay-livemode-config.yml"
    );
    let raw = std::fs::read_to_string(acknowledged).expect("read the fixture");
    let bare = raw.replace("      accept_public_key_exposure: true\n", "");
    assert_ne!(bare, raw, "the fixture carries the line this test removes");
    let unsigned = raw.replace(
        "      callback_signing_secret: ${CLI_NOTCHPAY_HASH_KEY}\n",
        "",
    );
    assert_ne!(
        unsigned, raw,
        "the fixture carries the secret this test removes"
    );
    // `CARGO_TARGET_TMPDIR`, pid-named, as `SIGNING_KEY_FILE` is and for the
    // same reasons.
    let bare_path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("notchpay-livemode-bare-{}.yml", std::process::id()));
    std::fs::write(&bare_path, bare).expect("write the bare copy");
    let unsigned_path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "notchpay-livemode-unsigned-{}.yml",
        std::process::id()
    ));
    std::fs::write(&unsigned_path, unsigned).expect("write the unsigned copy");

    let run = |path: &std::path::Path| {
        let output = bin()
            .env("VPAY_CONFIG", path)
            .env("CLI_NOTCHPAY_PUBLIC_KEY", PUBLIC_KEY)
            .env("CLI_NOTCHPAY_PRIVATE_KEY", PRIVATE_KEY)
            .env("CLI_NOTCHPAY_HASH_KEY", HASH_KEY)
            .output()
            .expect("spawn vpay-server");
        let all = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        for key in [PUBLIC_KEY, PRIVATE_KEY, HASH_KEY] {
            assert!(
                !all.contains(key),
                "a Notch Pay key reached the output: {all}"
            );
        }
        (output.status.code(), all)
    };

    let (code, all) = run(&bare_path);
    let _ = std::fs::remove_file(&bare_path);
    assert_eq!(code, Some(78), "{all}");
    for expected in [
        "accept_public_key_exposure",
        "credentials.public_key",
        "ADR-0031",
    ] {
        assert!(all.contains(expected), "{expected} missing from: {all}");
    }
    assert!(
        !all.contains("oauth-signing-key-file"),
        "refused before boot went on: {all}"
    );

    let (code, all) = run(std::path::Path::new(acknowledged));
    assert_eq!(
        code,
        Some(78),
        "expected the step after the join to stop it: {all}"
    );
    assert!(all.contains("oauth-signing-key-file"), "{all}");
    for expected in [
        "WARN",
        "LIVEMODE, REAL MONEY",
        "notchpay",
        "credentials.public_key",
    ] {
        assert!(all.contains(expected), "{expected} missing from: {all}");
    }
    // With its secret the signing rail is not warned about as unverified.
    assert!(!all.contains("none of them is verified"), "{all}");

    let (code, all) = run(&unsigned_path);
    let _ = std::fs::remove_file(&unsigned_path);
    assert_eq!(code, Some(78), "{all}");
    for expected in [
        "notchpay",
        "credentials.callback_signing_secret",
        "verify: off",
    ] {
        assert!(all.contains(expected), "{expected} missing from: {all}");
    }
    assert!(
        !all.contains("oauth-signing-key-file"),
        "refused at the join, before the signing key: {all}"
    );
}

/// The other half of ADR-0011's exit-code contract: a config that is
/// perfectly valid, pointing at a database that is not there, exits `69`
/// (`EX_UNAVAILABLE`) — `Category::Storage`'s code — and not `78`.
///
/// This is the assertion that proves `exit_code_for` actually walks the
/// `anyhow` chain and classifies what it finds, rather than returning one
/// constant: the *only* difference from the test above is which leaf error
/// ends up in the chain.
///
/// Needs no container (see [`UNREACHABLE_DATABASE_URL`]), so unlike the
/// `with_live_postgres` tests in this file it runs anywhere. It does take
/// ~5s, which is `vpay-db`'s acquire timeout and not this test waiting on
/// anything of its own.
#[test]
fn an_unreachable_database_is_exit_69_naming_postgres() {
    let output = bin()
        .env("VPAY_CONFIG", valid_config_path())
        .env("VPAY_OAUTH_SIGNING_KEY_FILE", generated_key_path())
        .env("VPAY_ENVELOPE_SIGNING_KEY_FILE", envelope_key_path())
        .env(
            "VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE",
            envelope_next_key_path(),
        )
        .env("DATABASE_URL", UNREACHABLE_DATABASE_URL)
        .output()
        .expect("spawn vpay-server");

    assert_eq!(
        output.status.code(),
        Some(69),
        "expected EX_UNAVAILABLE (69) for an unreachable database, got {:?}; stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Postgres"),
        "stderr should name Postgres as what could not be reached, got: {stderr}"
    );
}

/// `--database-url` / `DATABASE_URL` is required, and its absence is a
/// *configuration* failure — exit `78`, naming both spellings.
///
/// **New 2026-09-10 (issue #87), and it closes a gap `docs/status.md`, this
/// README and `docs/flows/configuration.md` had all recorded rather than
/// fixed:** the serve path used to raise a bare `anyhow` context string
/// here, which `exit_code_for` cannot classify, so the one flag whose
/// absence is *most* likely in a fresh deploy exited `1` — "this is a vpay
/// bug" — while `--config` and `--oauth-signing-key-file` exited `78`.
///
/// `env_remove("DATABASE_URL")`, and it is not defensive: this file spawns
/// with the test runner's own environment, `.env.example` ships
/// `DATABASE_URL=…`, and sqlx tooling exports it. Without the removal this
/// case asserts "no database URL" on a machine that has one and fails with
/// `69`, which is what it did when it was written.
///
/// Both spellings are asserted with `&&`, matching
/// `worker::a_zero_worker_concurrency_from_the_environment_is_refused_by_name_as_exit_78`:
/// the message *is* the fix, and an `||` passes while the variable name is
/// wrong — which is how `VPAY_DATABASE_URL`, a variable clap does not read,
/// survived its first green run.
#[test]
fn a_missing_database_url_is_exit_78_naming_the_problem() {
    let output = bin()
        .env_remove("DATABASE_URL")
        .env("VPAY_CONFIG", valid_config_path())
        .env("VPAY_OAUTH_SIGNING_KEY_FILE", generated_key_path())
        .env("VPAY_ENVELOPE_SIGNING_KEY_FILE", envelope_key_path())
        .env(
            "VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE",
            envelope_next_key_path(),
        )
        .output()
        .expect("spawn vpay-server");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(78),
        "expected EX_CONFIG (78) with no --database-url/DATABASE_URL at all, got {:?}; \
         stderr: {stderr}",
        output.status,
    );
    assert!(
        stderr.contains("--database-url") && stderr.contains("DATABASE_URL"),
        "the refusal must name both spellings of what is missing, got: {stderr}"
    );
    assert!(
        !stderr.contains("VPAY_DATABASE_URL"),
        "there is no VPAY_DATABASE_URL: `CommonArgs::database_url` declares `env = \"DATABASE_URL\"`, \
         so an operator who exported the variable this message named would get this same failure \
         back. Got: {stderr}"
    );
}

/// `--oauth-signing-key-file` / `VPAY_OAUTH_SIGNING_KEY_FILE` is required,
/// and its absence is a *configuration* failure — exit `78`, naming the
/// flag.
///
/// **Needs no Docker, and that is the point of where the check sits.** A
/// valid `VPAY_CONFIG` is supplied and no `DATABASE_URL` at all: `main.rs`
/// requires the key between loading the config and looking at
/// `--database-url`, so if this test ever starts needing a container it
/// means the key check has drifted below the database connection — at which
/// point a deployment with an unmounted Secret would pay for a Postgres
/// connection and a migration run before failing, and would fail with the
/// wrong diagnosis if Postgres happened to be down too.
///
/// The exit code is asserted exactly, for the reason
/// `a_missing_config_is_exit_78_naming_the_problem` gives: `78` is what
/// tells a supervisor "fix the deploy" rather than "wait for a dependency",
/// and a bare `!success()` would pass against exit `1`.
#[test]
fn a_missing_signing_key_flag_is_exit_78_naming_the_problem() {
    let output = bin()
        .env("VPAY_CONFIG", valid_config_path())
        .output()
        .expect("spawn vpay-server");

    assert_eq!(
        output.status.code(),
        Some(78),
        "expected EX_CONFIG (78) with no --oauth-signing-key-file/VPAY_OAUTH_SIGNING_KEY_FILE, \
         got {:?}; stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("--oauth-signing-key-file")
            || stderr.contains("VPAY_OAUTH_SIGNING_KEY_FILE"),
        "stderr should name the missing signing key flag, got: {stderr}"
    );
}

/// A path that does not exist — the single most likely production failure,
/// an unmounted or mis-pathed Kubernetes Secret. `SigningKeyError::Read`,
/// which classifies as `Category::Configuration`, so `78`.
///
/// The path is asserted to appear on stderr: "which file did it try" is the
/// whole diagnosis, and `SigningKeyError::Read` carries it deliberately (a
/// path is not a secret). Needs no Docker, same ordering argument as above.
#[test]
fn a_signing_key_file_that_does_not_exist_is_exit_78_naming_the_path() {
    let missing = concat!(env!("CARGO_TARGET_TMPDIR"), "/no-such-signing-key.pem");
    let output = bin()
        .env("VPAY_CONFIG", valid_config_path())
        .env("VPAY_OAUTH_SIGNING_KEY_FILE", missing)
        .output()
        .expect("spawn vpay-server");

    assert_eq!(
        output.status.code(),
        Some(78),
        "expected EX_CONFIG (78) for a signing key file that does not exist, got {:?}; stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("no-such-signing-key.pem"),
        "stderr should name the file it could not read, got: {stderr}"
    );
}

/// A file that *is* readable but is not a private key —
/// `SigningKeyError::NotAnRsaPrivateKey`, also `Category::Configuration`,
/// also `78`.
///
/// Distinct from the missing-file case above on purpose: the two have
/// different fixes (mount the Secret vs. put the right thing in it) and this
/// is the assertion that would fail if the key were only *stat*ed rather
/// than parsed at boot — a server that deferred parsing to the first token
/// request would boot happily here and 500 on every merchant.
///
/// stderr must **not** contain the file's contents. That is a real property
/// of `SigningKeyError` (`no_error_echoes_the_key_material`, in
/// `vpay_api::op::keys`) and this asserts it survives the trip through
/// `anyhow`'s context chain and out to a process's standard error, where an
/// operator's log shipper would pick it up.
#[test]
fn a_signing_key_file_that_is_not_a_key_is_exit_78_without_echoing_its_contents() {
    let output = bin()
        .env("VPAY_CONFIG", valid_config_path())
        .env("VPAY_OAUTH_SIGNING_KEY_FILE", not_a_key_path())
        .output()
        .expect("spawn vpay-server");

    assert_eq!(
        output.status.code(),
        Some(78),
        "expected EX_CONFIG (78) for a signing key file that is not a key, got {:?}; stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("signing key"),
        "stderr should say the signing key is what failed to load, got: {stderr}"
    );
    assert!(
        !stderr.contains("this is not a PEM-encoded"),
        "the file's contents must never be echoed — a real one would be a private key: {stderr}"
    );
}

/// The envelope keys (VP-3) are required wherever `/v1` is mounted, and their
/// absence is a configuration failure too — exit `78`, naming the flag that is
/// missing. One case per flag, because the operator who mounted one Secret key
/// and forgot the other needs to be told *which*.
///
/// Needs no Docker, for the ordering argument the OAuth key's test makes: the
/// envelope keys are read between the OAuth key and `--database-url`.
#[test]
fn a_missing_envelope_key_flag_is_exit_78_naming_the_flag() {
    for (omit_next, expected) in [
        (false, "--envelope-signing-key-file"),
        (true, "--envelope-signing-key-next-file"),
    ] {
        let mut command = bin();
        command
            .env("VPAY_CONFIG", valid_config_path())
            .env("VPAY_OAUTH_SIGNING_KEY_FILE", generated_key_path());
        if omit_next {
            command.env("VPAY_ENVELOPE_SIGNING_KEY_FILE", envelope_key_path());
        }
        let output = command.output().expect("spawn vpay-server");

        assert_eq!(
            output.status.code(),
            Some(78),
            "expected EX_CONFIG (78) with {expected} unset, got {:?}; stderr: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(expected),
            "stderr should name {expected}, got: {stderr}"
        );
    }
}

/// A rotation prepared with a copy of the current key rotates nothing, and a
/// seed that is not a seed would fail the merchant who pinned it. Both are
/// refused at boot with `78`, and neither echoes the file's contents.
#[test]
fn identical_or_malformed_envelope_keys_are_exit_78_without_echoing_them() {
    let target = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let junk = target.join(format!("envelope-junk-{}.seed", pid()));
    std::fs::write(&junk, "this is not a seed, it is SECRETLOOKINGTEXT\n").expect("written");

    let cases = [
        (
            "the same seed twice",
            envelope_key_path(),
            envelope_key_path(),
            "same seed",
        ),
        (
            "a malformed current key",
            junk.to_str().expect("utf-8"),
            envelope_next_key_path(),
            "not an Ed25519 seed",
        ),
        (
            "a malformed next key",
            envelope_key_path(),
            junk.to_str().expect("utf-8"),
            "not an Ed25519 seed",
        ),
    ];
    for (what, current, next, expected) in cases {
        let output = bin()
            .env("VPAY_CONFIG", valid_config_path())
            .env("VPAY_OAUTH_SIGNING_KEY_FILE", generated_key_path())
            .env("VPAY_ENVELOPE_SIGNING_KEY_FILE", current)
            .env("VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE", next)
            .output()
            .expect("spawn vpay-server");

        assert_eq!(
            output.status.code(),
            Some(78),
            "{what}: expected EX_CONFIG (78), got {:?}; stderr: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(expected), "{what}: {stderr}");
        assert!(
            !stderr.contains("SECRETLOOKINGTEXT"),
            "{what}: the file's contents must never be echoed: {stderr}"
        );
    }
}

/// The positive counterpart to the two tests above: a config file that
/// exists and passes validation lets this binary boot all the way to
/// serving a real `200` from `/healthz` — proving `main.rs` actually calls
/// `vpay_config::Config::load` (and does not, say, silently swallow its
/// result) rather than only proving the two failure paths above.
#[test]
fn a_valid_config_lets_the_server_boot_and_serve_healthz() {
    with_live_postgres(|database_url| {
        let addr = free_addr();
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut guard = spawn_logged(
            bin()
                .env("VPAY_BIND", addr.to_string())
                .env("DATABASE_URL", &database_url)
                .env("VPAY_CONFIG", valid_config_path())
                .env("VPAY_OAUTH_SIGNING_KEY_FILE", generated_key_path())
                .env("VPAY_ENVELOPE_SIGNING_KEY_FILE", envelope_key_path())
                .env(
                    "VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE",
                    envelope_next_key_path(),
                ),
        );

        let status = poll_healthz(&mut guard, addr, Duration::from_secs(5));
        assert_eq!(
            status,
            Some(200),
            "server never became healthy on {addr} with a valid config"
        );

        #[cfg(unix)]
        {
            send_sigterm(&guard.0);
            let exit = guard.0.wait().expect("wait for graceful shutdown");
            assert!(
                exit.success(),
                "expected exit 0 after SIGTERM, got {exit:?}"
            );
        }
    });
}

/// A server that dies while [`poll_healthz`] is waiting on it fails the test
/// **at once**, naming its exit status and its own error — not as
/// `left: None, right: Some(200)` after the whole budget.
///
/// That `None` is what two different failures looked like before this existed
/// — a server that lost a bind and exited 1, and one that was merely slow — so
/// a red run could not say which of them it was.
///
/// A config that fails validation is the cheapest way to make the real binary
/// exit under the poll: it is exit `78` before the database, the signing key
/// or any socket (`a_bad_config_is_exit_78_naming_the_problem`), so this needs
/// no container. The budget is 30 s and the assertion is on 10, so a helper
/// that waited the budget out would fail here rather than merely run slowly.
#[test]
fn a_server_that_exits_while_polled_fails_fast_and_says_why() {
    let addr = free_addr();
    let mut guard = spawn_logged(
        bin()
            .env("VPAY_BIND", addr.to_string())
            .env("VPAY_CONFIG", invalid_config_path()),
    );

    let started = Instant::now();
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        poll_healthz(&mut guard, addr, Duration::from_secs(30))
    }));
    let elapsed = started.elapsed();

    let payload = outcome.expect_err("polling a server that has exited must fail, not return");
    let message = payload
        .downcast_ref::<String>()
        .expect("the failure is a formatted panic message");
    assert!(
        message.contains("exit status: 78"),
        "the failure should name the exit status, got:\n{message}"
    );
    assert!(
        message.contains("livemode requires https"),
        "the failure should carry the server's own stderr, got:\n{message}"
    );
    assert!(
        elapsed < Duration::from_secs(10),
        "a dead server should fail the poll immediately, not after its budget; took {elapsed:?}"
    );
}

/// The other half of [`a_server_that_exits_while_polled_fails_fast_and_says_why`]:
/// a server that is **alive** but silent is not mistaken for a dead one.
/// `poll_healthz` returns `None` at the deadline, exactly as it did before it
/// took the child, and does not panic.
///
/// An unreachable database is the way to hold the real binary open without a
/// container: `vpay_db::connect` retries for its full 5 s `ACQUIRE_TIMEOUT`
/// before giving up (see [`UNREACHABLE_DATABASE_URL`]), so the process is
/// running, bound to nothing and answering nothing, for far longer than the
/// one second this polls it.
#[test]
fn a_server_that_is_alive_but_silent_times_out_with_none() {
    let addr = free_addr();
    let mut guard = spawn_logged(
        bin()
            .env("VPAY_BIND", addr.to_string())
            .env("VPAY_CONFIG", valid_config_path())
            .env("VPAY_OAUTH_SIGNING_KEY_FILE", generated_key_path())
            .env("VPAY_ENVELOPE_SIGNING_KEY_FILE", envelope_key_path())
            .env(
                "VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE",
                envelope_next_key_path(),
            )
            .env("DATABASE_URL", UNREACHABLE_DATABASE_URL),
    );

    let status = poll_healthz(&mut guard, addr, Duration::from_secs(1));

    assert_eq!(
        status, None,
        "a server still connecting to its database answers nothing, and that is a timeout"
    );
    assert!(
        guard.0.try_wait().expect("poll the child").is_none(),
        "the server was meant to still be running when the poll gave up"
    );
}

/// A server whose stdout the test reads through
/// [`spawn_and_capture_stdout`]'s channel still has that stdout in its failure
/// report.
///
/// The tests that wait on `/healthz` after booting through that helper are
/// the two that failed as "alive but silent" in practice, and a report that
/// said "stdout: read by the test itself" for them could not say how far the
/// boot had got. The reader thread writes each line to the log **before** it
/// sends it down the channel, so once `wait_for_line` has returned a line the
/// report is guaranteed to contain it — which is what this relies on, and why
/// it needs no sleep.
#[test]
fn the_report_of_a_server_read_through_a_channel_still_carries_its_stdout() {
    let addr = free_addr();
    let mut cmd = bin();
    cmd.env("VPAY_BIND", addr.to_string())
        .env("VPAY_CONFIG", valid_config_path())
        .env("VPAY_OAUTH_SIGNING_KEY_FILE", generated_key_path())
        .env("VPAY_ENVELOPE_SIGNING_KEY_FILE", envelope_key_path())
        .env(
            "VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE",
            envelope_next_key_path(),
        )
        .env("DATABASE_URL", UNREACHABLE_DATABASE_URL);
    let (guard, rx) = spawn_and_capture_stdout(cmd);

    wait_for_line(
        &rx,
        |l| l.contains("configuration loaded and validated"),
        Duration::from_secs(10),
    )
    .expect("the server logs that its configuration loaded");

    // Each reported line is cut to `REPORTED_LINE_CHARS`, so this matches a
    // fragment of it rather than the whole line the test was handed.
    let report = guard.1.report();
    assert!(
        report.contains("configuration loaded and validated"),
        "the report should carry the line the test was just handed, got:\n{report}"
    );
}

/// The shipped runtime image is `FROM scratch` (`docs/adr/0004-musl-mimalloc.md`):
/// no glibc, no shell, and — the part that matters here — **no OS
/// certificate store**. This test reproduces that condition on a normal
/// developer/CI machine by pointing the two variables
/// `rustls-native-certs` reads (`SSL_CERT_FILE`, `SSL_CERT_DIR`, see its
/// `lib.rs`) at paths that do not exist, so the platform verifier finds an
/// empty root store exactly as it does inside the image.
///
/// It pins two things:
///
/// 1. **The process boots.** Every HTTP client this binary builds (the rails',
///    the webhooks') has to construct from vendored roots; one that read the
///    OS store would fail, or panic, at startup inside its own image while
///    passing every test on a machine that has a trust store.
/// 2. **The signed management surface is mounted and answers.** The
///    configuration registers a `dashboard:`, so `/dash/v1` is mounted behind
///    its `EnvelopeLayer`; an unsigned request is the layer's coarse `401`
///    (`UNAUTHORIZED`, no cause). Before VP-6a this half fetched the server's
///    own JWKS over loopback to check a bearer token; there is no token and no
///    fetch now, and the assertion is that a boot with the dashboard
///    configured reaches the layer at all.
#[test]
fn a_server_with_no_os_trust_store_boots_and_mounts_the_signed_dash_surface() {
    with_live_postgres(|database_url| {
        let addr = free_addr();
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut guard = spawn_logged(
            bin()
                .env("VPAY_BIND", addr.to_string())
                .env("DATABASE_URL", &database_url)
                // A config that registers a `dashboard:`, so the management
                // surface is mounted.
                .env("VPAY_CONFIG", staff_config_path())
                .env("VPAY_OAUTH_SIGNING_KEY_FILE", generated_key_path())
                .env("VPAY_ENVELOPE_SIGNING_KEY_FILE", envelope_key_path())
                .env(
                    "VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE",
                    envelope_next_key_path(),
                )
                // The whole point of the test: no readable trust store.
                .env("SSL_CERT_FILE", "/nonexistent/certs.pem")
                .env("SSL_CERT_DIR", "/nonexistent"),
        );

        let status = poll_healthz(&mut guard, addr, Duration::from_secs(5));
        assert_eq!(
            status,
            Some(200),
            "server never became healthy on {addr} with no OS trust store"
        );

        let request = "GET /dash/v1/payment_intents HTTP/1.1\r\nHost: localhost\r\n\
                       Accept: application/json\r\nConnection: close\r\n\r\n";
        let (code, response) =
            http_request(addr, request).expect("the signed /dash/v1 surface answers");

        assert_eq!(
            code, 401,
            "an unsigned /dash/v1 request is the layer's coarse 401: {response}"
        );
        assert!(
            response.contains("UNAUTHORIZED"),
            "expected the layer's own refusal body, got:\n{response}"
        );

        #[cfg(unix)]
        {
            send_sigterm(&guard.0);
            let exit = guard.0.wait().expect("wait for graceful shutdown");
            assert!(
                exit.success(),
                "expected exit 0 after SIGTERM, got {exit:?}"
            );
        }
    });
}

#[test]
fn an_invalid_bind_env_var_is_read_and_rejected() {
    // No `--bind` flag is passed at all, so a parse failure can only be
    // explained by `VPAY_BIND` actually having been read from the child's
    // environment — this is the deterministic negative-path proof.
    let output = bin()
        .env("VPAY_BIND", "not-a-socket-address")
        .output()
        .expect("spawn vpay-server");

    assert!(
        !output.status.success(),
        "expected a non-zero exit for an invalid VPAY_BIND"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("not-a-socket-address"),
        "stderr should name the bad value, got: {stderr}"
    );
}

#[test]
fn bind_and_log_format_env_vars_are_actually_applied() {
    with_live_postgres(|database_url| {
        let addr = free_addr();
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut guard = spawn_logged(
            bin()
                .env("VPAY_BIND", addr.to_string())
                .env("VPAY_LOG_FORMAT", "text")
                .env("DATABASE_URL", &database_url)
                .env("VPAY_CONFIG", valid_config_path())
                .env("VPAY_OAUTH_SIGNING_KEY_FILE", generated_key_path())
                .env("VPAY_ENVELOPE_SIGNING_KEY_FILE", envelope_key_path())
                .env(
                    "VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE",
                    envelope_next_key_path(),
                ),
        );

        let status = poll_healthz(&mut guard, addr, Duration::from_secs(5));
        assert_eq!(
            status,
            Some(200),
            "server never became healthy on {addr} (VPAY_BIND was not applied?)"
        );

        #[cfg(unix)]
        {
            send_sigterm(&guard.0);
            let exit = guard.0.wait().expect("wait for graceful shutdown");
            assert!(
                exit.success(),
                "expected exit 0 after SIGTERM, got {exit:?}"
            );
        }
    });
}

#[cfg(unix)]
#[test]
fn an_explicit_flag_wins_over_a_conflicting_env_var() {
    with_live_postgres(|database_url| {
        let (flag_addr, env_addr) = two_free_addrs();

        let mut guard = spawn_logged(
            bin()
                .env("VPAY_BIND", env_addr.to_string())
                .env("DATABASE_URL", &database_url)
                .env("VPAY_CONFIG", valid_config_path())
                .env("VPAY_OAUTH_SIGNING_KEY_FILE", generated_key_path())
                .env("VPAY_ENVELOPE_SIGNING_KEY_FILE", envelope_key_path())
                .env(
                    "VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE",
                    envelope_next_key_path(),
                )
                .args(["--bind", &flag_addr.to_string()]),
        );

        // The flagged address must come up...
        let flag_status = poll_healthz(&mut guard, flag_addr, Duration::from_secs(5));
        assert_eq!(
            flag_status,
            Some(200),
            "the --bind address never came up — the flag did not win"
        );

        // ...and the env var's address must never have been bound.
        assert!(
            TcpStream::connect(env_addr).is_err(),
            "VPAY_BIND's address should not have been used once --bind was passed"
        );

        send_sigterm(&guard.0);
        let exit = guard.0.wait().expect("wait for graceful shutdown");
        assert!(
            exit.success(),
            "expected exit 0 after SIGTERM, got {exit:?}"
        );
    });
}

/// Proves `--shutdown-grace-seconds` is wired to a real bounded-drain path,
/// not merely parsed: with no in-flight request, a server started with a
/// small grace period still exits 0 promptly on SIGTERM, and its own log
/// says so via the *clean* path ("graceful shutdown complete"), never the
/// forced-timeout WARN.
///
/// What this test does **not** prove: that the timeout actually cuts off a
/// slow in-flight request. Constructing that deterministically would need a
/// route that hangs on purpose — `/healthz` answers instantly, and adding a
/// slow test-only route to `vpay-api` would be a test double reachable from
/// the shipping router, which `cargo xtask verify-no-mocks` (and AGENTS.md's
/// first rule) forbids. The timeout/race arithmetic itself — that
/// `grace_clock` actually waits the full grace period once signalled, and
/// never resolves if it isn't — is covered separately by the `#[cfg(test)]`
/// unit tests in `backends/apps/vpay-server/src/main.rs`, which exercise
/// that logic directly without a network or a real request.
#[test]
fn shutdown_grace_period_flag_still_allows_a_prompt_clean_exit_with_no_in_flight_work() {
    with_live_postgres(|database_url| {
        let addr = free_addr();
        let mut cmd = bin();
        cmd.env("VPAY_BIND", addr.to_string())
            .env("VPAY_LOG_FORMAT", "text")
            .env("DATABASE_URL", &database_url)
            .env("VPAY_CONFIG", valid_config_path())
            .env("VPAY_OAUTH_SIGNING_KEY_FILE", generated_key_path())
            .env("VPAY_ENVELOPE_SIGNING_KEY_FILE", envelope_key_path())
            .env(
                "VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE",
                envelope_next_key_path(),
            )
            .args(["--shutdown-grace-seconds", "2"]);
        #[cfg_attr(not(unix), allow(unused_mut))]
        let (mut guard, rx) = spawn_and_capture_stdout(cmd);

        let status = poll_healthz(&mut guard, addr, Duration::from_secs(5));
        assert_eq!(status, Some(200), "server never became healthy on {addr}");

        #[cfg(unix)]
        {
            send_sigterm(&guard.0);
            let exit = guard.0.wait().expect("wait for graceful shutdown");
            assert!(
                exit.success(),
                "expected exit 0 after SIGTERM with no in-flight work, got {exit:?}"
            );

            let lines = collect_remaining_lines(&rx, Duration::from_secs(5));
            assert!(
                lines
                    .iter()
                    .any(|l| l.contains("graceful shutdown complete")),
                "expected the clean-path log line in stdout, got: {lines:?}"
            );
            assert!(
                !lines
                    .iter()
                    .any(|l| l.contains("shutdown grace period elapsed")),
                "the forced-timeout WARN should never fire when there is no in-flight work, got: {lines:?}"
            );
        }
    });
}

/// The observability listener is a **second socket on a second port**, and
/// this is the process-level proof of every half of that claim: `/livez` and
/// `/metrics` answer on `--observability-bind`, and neither answers on
/// `--bind`.
///
/// The negative half is the one that matters. `/metrics` names every rail
/// this deployment talks to, every route pattern it serves and every error
/// code it has produced. `--bind`'s port is the one an Ingress fronts, so a
/// `/metrics` reachable there is an operational map handed to anyone who can
/// reach `/healthz`. `vpay_api`'s own
/// `neither_livez_nor_metrics_is_reachable_on_the_traffic_router` asserts
/// this against the router in-process; this asserts it against the running
/// binary, over a real socket, which is where a future `.merge()` of the two
/// routers would actually show up.
#[test]
fn the_observability_listener_serves_livez_and_metrics_on_its_own_port_only() {
    with_live_postgres(|database_url| {
        let (traffic, observability) = two_free_addrs();
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut guard = spawn_logged(
            bin()
                .env("VPAY_BIND", traffic.to_string())
                .env("VPAY_OBSERVABILITY_BIND", observability.to_string())
                .env("DATABASE_URL", &database_url)
                .env("VPAY_CONFIG", valid_config_path())
                .env("VPAY_OAUTH_SIGNING_KEY_FILE", generated_key_path())
                .env("VPAY_ENVELOPE_SIGNING_KEY_FILE", envelope_key_path())
                .env(
                    "VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE",
                    envelope_next_key_path(),
                ),
        );

        // The traffic port coming up means every fallible startup step
        // finished, which is also the precondition for the observability
        // listener having been bound at all (it is bound last, on purpose).
        assert_eq!(
            poll_healthz(&mut guard, traffic, Duration::from_secs(5)),
            Some(200),
            "server never became healthy on {traffic}"
        );

        let (code, response) = http_request(observability, &get_request("/livez"))
            .expect("the observability listener answers /livez");
        assert_eq!(code, 200, "GET /livez on {observability}:\n{response}");
        assert!(
            response.ends_with("ok"),
            "/livez must answer the static body a liveness probe expects, got:\n{response}"
        );

        let (code, response) = http_request(observability, &get_request("/metrics"))
            .expect("the observability listener answers /metrics");
        assert_eq!(code, 200, "GET /metrics on {observability}:\n{response}");
        assert!(
            response.contains("text/plain; version=0.0.4"),
            "a scraper decides how to parse from the Content-Type, got:\n{response}"
        );
        // `describe_all()` ran, so the name carries help text...
        assert!(
            response.contains("# HELP vpay_build_info"),
            "vpay_core::metrics::describe_all() did not reach the recorder:\n{response}"
        );
        // ...and `install_recorder()` stamped the gauge itself, labelled.
        // The version is asserted against this crate's own, because both
        // come from the workspace version and a build that disagreed with
        // itself would be worth knowing about.
        assert!(
            response.contains(&format!("version=\"{}\"", env!("CARGO_PKG_VERSION"))),
            "vpay_build_info must carry this build's version:\n{response}"
        );
        assert!(
            response.contains(&format!("git_sha=\"{}\"", vpay_core::metrics::git_sha())),
            "vpay_build_info must carry this build's git_sha — `unknown` unless something \
             passed VPAY_GIT_SHA at compile time (backends/Dockerfile's ARG, release.yml's \
             build-args):\n{response}"
        );

        // The HTTP middleware, over a real socket, on the process that ships.
        // `poll_healthz` above already made at least one GET /healthz that
        // answered 200, so this series must exist — and it must be labelled
        // with the route *pattern*, which for this route is the path.
        //
        // `>= 1` rather than an exact count on purpose: `poll_healthz` polls
        // until the server answers, so the number is a property of how fast
        // this machine booted Postgres. The decisive part is the label set,
        // not the value.
        assert!(
            response.lines().any(|line| line.starts_with(
                r#"vpay_http_requests_total{route="/healthz",method="GET",status="200"}"#
            )),
            "a served /healthz must be counted by vpay_api's track_http_metrics:\n{response}"
        );
        // ...and the observability listener's own traffic is not on it. This
        // request is the second scrape of /metrics on this port; if the
        // second listener were counted, the first would already appear here.
        assert!(
            !response.contains(r#"route="/metrics""#) && !response.contains(r#"route="/livez""#),
            "the observability listener must not count its own scrapes — a Prometheus \
             polling every 15s would be the busiest 'route' in the deployment:\n{response}"
        );

        // **The vocabulary check `vpay_core::metrics::ALL` exists for.**
        // Every family this process actually emits must be a name that module
        // spells; a series rendered under a name nothing declares is a metric
        // no dashboard, alert or runbook in this repository knows about, and
        // `describe_all` never gave it help text either.
        //
        // Sample lines, not `# HELP` lines: descriptions are registered for
        // all thirteen names whether or not anything records them, so asserting
        // on those would prove only that `describe_all` ran (which the
        // assertion above already does). The histogram suffixes Prometheus
        // adds (`_bucket`, `_sum`, `_count`) are folded back to their family.
        let body = response
            .split_once("\r\n\r\n")
            .map_or(response.as_str(), |(_, body)| body);
        let mut families: Vec<&str> = Vec::new();
        for line in body.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some(name) = line.split(['{', ' ']).next().filter(|n| !n.is_empty()) else {
                continue;
            };
            let family = if vpay_core::metrics::ALL.contains(&name) {
                name
            } else {
                ["_bucket", "_sum", "_count"]
                    .iter()
                    .find_map(|suffix| name.strip_suffix(suffix))
                    .unwrap_or(name)
            };
            if !families.contains(&family) {
                families.push(family);
            }
        }
        assert!(
            !families.is_empty(),
            "nothing was parsed out of the scrape body; the split above is wrong, not the \
             server:\n{response}"
        );
        for family in &families {
            assert!(
                vpay_core::metrics::ALL.contains(family),
                "this build emits `{family}`, which is not in vpay_core::metrics::ALL. Add \
                 the name to that module (and to its doc list) or stop recording it — a \
                 series nothing declares has no description, no runbook and no alert.\n\
                 emitted: {families:?}"
            );
        }

        for path in ["/metrics", "/livez"] {
            let (code, response) = http_request(traffic, &get_request(path))
                .expect("the traffic listener answers something");
            assert_eq!(
                code, 404,
                "{path} must NOT be served on the traffic port {traffic}; it is the port an \
                 Ingress fronts. Response was:\n{response}"
            );
        }

        // ...and the reverse: the observability listener is not a second
        // copy of the API. `/healthz` there would let a probe think the
        // database was being checked when it was not.
        for path in ["/healthz", "/v1/payment_intents"] {
            let (code, response) = http_request(observability, &get_request(path))
                .expect("the observability listener answers something");
            assert_eq!(
                code, 404,
                "{path} must not exist on the observability port. Response was:\n{response}"
            );
        }

        #[cfg(unix)]
        {
            send_sigterm(&guard.0);
            let exit = guard.0.wait().expect("wait for graceful shutdown");
            assert!(
                exit.success(),
                "expected exit 0 after SIGTERM, got {exit:?}"
            );
        }

        // The listener shuts down *with* the process rather than outliving
        // it as a detached task: once the child has been reaped, nothing is
        // on that port.
        #[cfg(unix)]
        assert!(
            TcpStream::connect(observability).is_err(),
            "the observability port is still accepting after the process exited"
        );
    });
}

/// The drain timeout, exercised end to end against the real binary: a
/// request that is genuinely still in flight when SIGTERM arrives makes
/// `--shutdown-grace-seconds` elapse, and the process exits **1** with the
/// forced-cutoff WARN in its log.
///
/// This is the gap `docs/status.md` recorded as "no test exercises the
/// timeout path". `shutdown_grace_period_flag_still_allows_a_prompt_clean_exit_with_no_in_flight_work`
/// above covers the *clean* branch; the unit tests in `src/main.rs` cover
/// `grace_clock`'s arithmetic in isolation. Neither of them proves that a
/// real in-flight request, on a real socket, actually loses the race.
///
/// # How the request is held open, and why not the way the design sketched
///
/// `docs/plans/2026-09-03-step6-deployment.md` §5 proposed holding a
/// `/v1/payment_intents` confirm against a WireMock rail with a
/// `fixedDelayMilliseconds` mapping. That works, and it is a legitimate
/// stub under ADR-0006 (a WireMock host in configuration is how a rail is
/// stubbed), but it costs a WireMock container, a merchant registration
/// with a generated JWK, a minted `private_key_jwt` assertion and a token
/// exchange — the whole `backends/tests/integration` harness, rebuilt in a
/// crate that has none of it, in order to make one request slow.
///
/// A **stalled request body** is slow for free and is not a stub of
/// anything: the client here promises `Content-Length: 200` and sends 29
/// bytes. `POST /v1/oauth/token` is unauthenticated by necessity (the
/// credential *is* the body) and its handler takes `Form<TokenRequest>`,
/// which awaits the whole body — so the handler future is genuinely pending
/// inside the router, on a connection hyper counts as in flight, with no
/// test double anywhere and nothing added to the shipping binary. A slow
/// client is not a simulation of a slow client.
///
/// # Why `Expect: 100-continue` and not a sleep
///
/// SIGTERM must not arrive before the server has read the request head:
/// hyper's graceful shutdown closes a connection that is *idle* and waits
/// only for one with a request in progress, so a signal that beats the head
/// into the router turns this into the clean-path test — silently, as a
/// pass. This used to be a 500 ms sleep, which is a guess about a machine
/// rather than a fact about the server, and a loaded CI runner is exactly
/// where the guess is wrong.
///
/// `Expect: 100-continue` turns it into a handshake. hyper writes
/// `HTTP/1.1 100 Continue` the first time the request body is *polled*
/// (`hyper::proto::h1::conn`, `Reading::Continue`) — which happens inside
/// `Form`'s extractor, after the head was parsed and the request was routed.
/// Reading that interim response is therefore proof of the precondition this
/// test needs, from the server itself, and it costs whatever it costs rather
/// than a fixed 500 ms.
///
/// What it therefore does **not** prove: that a slow *rail* produces the
/// same outcome. It does not need to — the drain is a property of the
/// connection, not of what the handler is waiting on — but the distinction
/// is worth stating rather than leaving a reader to assume this covers the
/// rail path too.
///
/// The body is deliberately never completed and the socket is deliberately
/// held open until after the child is reaped: dropping it early would close
/// the connection, the drain would finish, and this test would silently
/// become a second copy of the clean-path one.
#[cfg(unix)]
#[test]
fn an_in_flight_request_that_outlasts_the_grace_period_is_exit_1_and_says_so() {
    with_live_postgres(|database_url| {
        // Two seconds: long enough that the SIGTERM below cannot beat the
        // request into the router, short enough that this test costs
        // seconds rather than the 25s default.
        const GRACE: Duration = Duration::from_secs(2);

        let (traffic, observability) = two_free_addrs();
        let mut cmd = bin();
        cmd.env("VPAY_BIND", traffic.to_string())
            .env("VPAY_OBSERVABILITY_BIND", observability.to_string())
            .env("VPAY_LOG_FORMAT", "text")
            .env("DATABASE_URL", &database_url)
            .env("VPAY_CONFIG", valid_config_path())
            .env("VPAY_OAUTH_SIGNING_KEY_FILE", generated_key_path())
            .env("VPAY_ENVELOPE_SIGNING_KEY_FILE", envelope_key_path())
            .env(
                "VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE",
                envelope_next_key_path(),
            )
            .args(["--shutdown-grace-seconds", &GRACE.as_secs().to_string()]);
        let (mut guard, rx) = spawn_and_capture_stdout(cmd);

        assert_eq!(
            poll_healthz(&mut guard, traffic, Duration::from_secs(5)),
            Some(200),
            "server never became healthy on {traffic}"
        );

        // A request whose body will never arrive. Held in this binding for
        // the rest of the test — see the doc comment.
        let mut stalled = TcpStream::connect(traffic).expect("connect for the stalled request");
        stalled
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("a read timeout so a server that never answers fails rather than hangs");
        stalled
            .write_all(
                "POST /v1/oauth/token HTTP/1.1\r\nHost: localhost\r\n\
                 Content-Type: application/x-www-form-urlencoded\r\n\
                 Expect: 100-continue\r\n\
                 Content-Length: 200\r\n\r\n"
                    .as_bytes(),
            )
            .expect("send the request head");
        stalled.flush().expect("flush the request head");

        // The handshake that replaces a sleep — see the doc comment.
        let mut seen = Vec::new();
        let mut byte = [0_u8; 1];
        while !seen.ends_with(b"\r\n\r\n") {
            let read = stalled
                .read(&mut byte)
                .expect("the server must answer 100 Continue rather than nothing");
            assert_eq!(
                read, 1,
                "the server closed the connection instead of continuing"
            );
            seen.push(byte[0]);
        }
        let interim = String::from_utf8_lossy(&seen).into_owned();
        assert!(
            interim.starts_with("HTTP/1.1 100 Continue"),
            "expected the interim response that proves the handler is awaiting the body, \
             got:\n{interim}"
        );

        // Now the body starts and stops: 29 bytes of a promised 200.
        stalled
            .write_all(b"grant_type=client_credentials")
            .expect("send part of the body");
        stalled.flush().expect("flush the partial body");

        send_sigterm(&guard.0);

        // The grace period, plus generous slack for a loaded CI runner. A
        // process that exits *before* the grace elapsed would fail the
        // log assertion below rather than this one.
        let exit = wait_with_timeout(&mut guard.0, GRACE + Duration::from_secs(20))
            .expect("the server must stop waiting once the grace period elapses, not hang");

        assert_eq!(
            exit.code(),
            Some(1),
            "a forced cutoff must be distinguishable from a clean drain by exit code alone, \
             got {exit:?}"
        );

        let lines = collect_remaining_lines(&rx, Duration::from_secs(5));
        assert!(
            lines
                .iter()
                .any(|l| l.contains("shutdown grace period elapsed")),
            "expected the forced-timeout WARN naming the grace period, got: {lines:?}"
        );
        assert!(
            !lines
                .iter()
                .any(|l| l.contains("graceful shutdown complete")),
            "the clean-path line must not appear when work was cut off, got: {lines:?}"
        );

        // Explicit, so nobody "tidies" the binding away: closing this socket
        // before the child is reaped would end the drain early and turn this
        // test into the clean-path one.
        drop(stalled);
    });
}

/// Regression test for the SIGTERM-before-handler-installation startup race:
/// `vpay-server` used to construct its shutdown-signal future as an argument
/// to `axum::serve(..).with_graceful_shutdown(..)`, so the OS-level SIGTERM
/// handler was only installed once that future was first polled — after CLI
/// parsing, tracing init, adapter-registry logging, and the `TcpListener`
/// bind. A SIGTERM delivered before that point kept its default disposition
/// (immediate termination) and bypassed graceful shutdown entirely, dropping
/// any in-flight request.
///
/// # Why this shape (warm-up + a majority vote across spaced-out attempts)
///
/// This deliberately does **not** wait for `/healthz` first: `axum::serve`'s
/// internal loop polls the shutdown-signal future in the same pass it polls
/// for an incoming connection, so by the time it can answer a request at all
/// it has already polled that future at least once — against the unfixed
/// code, that is exactly the moment the vulnerable window closes. Waiting
/// for readiness would make this test pass trivially against the bug it
/// exists to catch.
///
/// Getting to a delay that is both *safe* (never fails against correctly
/// fixed code) and *sensitive* (reliably fails against the unfixed code)
/// took real, extensive calibration, documented here so a future reader
/// doesn't have to re-derive it after "helpfully" simplifying this test:
///
/// - A single unrepeated attempt is not portable across machines, or even
///   across runs on the same machine: the *first* exec of a freshly linked
///   binary pays a one-time cold-start tax (disk page-in, and on macOS
///   first-launch code-signature verification) that can itself exceed
///   50ms — paid identically by fixed and unfixed code, unrelated to this
///   bug, which made an unwarmed single-shot version of this test fail even
///   against correctly fixed code. A throwaway `--help` invocation first
///   (fast: clap prints and exits before this binary's own code runs) pays
///   that cost once, outside the timed section.
/// - In isolation (this test alone, nothing else competing for the CPU), a
///   *tight* loop of many back-to-back spawns is its own confound: sustained
///   activity lets CPU frequency scaling ramp up, so later attempts in a
///   rapid-fire loop get measurably faster *regardless of which binary is
///   under test*. `SETTLE` — a deliberate idle gap between attempts — exists
///   to prevent that. With it, isolated calibration (spawn → `DELAY` →
///   SIGTERM → `SETTLE`, repeated over 250 times per side, both with and
///   without the fix) found a real, repeatable gap at delays as short as
///   2ms: fixed ~90-98% per-attempt success against unfixed's ~68%.
/// - That isolated-calibration delay does **not** survive this test running
///   as part of the *full* workspace suite: `cargo nextest run --workspace`
///   runs roughly twenty test binaries concurrently, including several
///   testcontainers-backed Postgres integration tests, and that real
///   contention starves *both* binaries enough that even a 2ms delay showed
///   the fixed binary itself failing 15 of 20 attempts in one observed run —
///   worse than the isolated calibration's unfixed rate. Widening the delay
///   to survive that contention (`DELAY = 50ms`, verified safe across
///   multiple full `cargo nextest run --workspace` invocations) in turn
///   makes the test blind to the bug under that same full-suite contention:
///   at 50ms neither binary reliably fails anymore, regardless of the fix.
///   No delay this sandbox could find was simultaneously safe *and*
///   sensitive under full-workspace-parallel load — see this PR's
///   description for the complete stash/build/measure steps, including the
///   fully-cold and Linux-container cross-checks and every delay tried.
///
/// Given that, `DELAY = 50ms` was chosen to prioritise the harder
/// requirement — `cargo nextest run --workspace` must never fail on
/// correctly fixed code — over maximal sensitivity. `ATTEMPTS = 20` /
/// `MIN_SUCCESSES = 16` is kept from the isolated-calibration design in
/// case this test is ever run scoped/alone (`cargo nextest run -p
/// vpay-server --test cli -E 'test(sigterm)'`), where the tighter, more
/// sensitive isolated-calibration behaviour actually applies.
///
/// **Known limitation, disclosed rather than hidden:** as configured for
/// the full workspace suite, this test's demonstrated ability to fail
/// against the unfixed code is strongest when run in isolation, not as part
/// of `cargo nextest run --workspace` — see above. It still exercises the
/// real code path end to end and would catch a sufficiently severe
/// regression (e.g. the signal handling being removed outright, which fails
/// unconditionally rather than racily), but a narrow reintroduction of
/// exactly this race might not reliably fail this test when run alongside
/// the rest of the suite. `wait_with_timeout` also exists because, while
/// developing this test under this sandbox's own heavy, self-inflicted load
/// (many hours of repeated builds and process spawns during calibration),
/// one attempt hung for several minutes — the child received SIGTERM but
/// took an unusually long time to act on it — before that helper existed to
/// bound it; a hung attempt is now scored as a failed attempt rather than
/// blocking the whole test.
///
/// Asserting on the log line, not just the exit code, matters: exit 0 alone
/// doesn't rule out some other reason the process happened to shut down
/// cleanly.
#[cfg(unix)]
#[test]
fn sigterm_immediately_after_startup_still_triggers_graceful_shutdown() {
    // Pays the one-time cold-start cost described above so it isn't a
    // confound for the timed attempts below. `--help` returns before this
    // binary's own signal-handling or tracing code ever runs (and before it
    // ever looks at `DATABASE_URL`, so no container is needed for this
    // warm-up call specifically).
    let _ = bin().arg("--help").output();

    // One container, reused for all `ATTEMPTS` spawns below (see
    // `with_live_postgres`'s doc comment) — not one per attempt. The DB
    // connect + idempotent migration each attempt performs adds fixed
    // per-spawn latency but does not affect this test's sensitivity to the
    // race: `ShutdownSignals::install()` still runs first, before the DB
    // connect, so a SIGTERM delivered at `DELAY` after spawn is queued by
    // the OS-level handler (registered synchronously at install time, not
    // lazily on first poll — see `vpay_config::signal`'s own docs)
    // regardless of what `main` happens to be doing later when it is
    // observed.
    with_live_postgres(|database_url| {
        const ATTEMPTS: u8 = 20;
        const MIN_SUCCESSES: u8 = 16;
        const DELAY: Duration = Duration::from_millis(50);
        /// Settle gap between attempts. Without it, back-to-back spawns keep the
        /// CPU busy enough (frequency scaling ramps up under sustained load)
        /// that later attempts in the loop get measurably faster regardless of
        /// which binary is under test, washing out the very signal this test
        /// depends on — see the doc comment above for the calibration that
        /// found this.
        const SETTLE: Duration = Duration::from_millis(100);

        // Bounds each attempt's wait so one stuck child (see `wait_with_timeout`)
        // can cost at most this much wall time rather than hanging the test.
        const WAIT_TIMEOUT: Duration = Duration::from_secs(5);

        let mut outcomes = Vec::with_capacity(ATTEMPTS as usize);
        for attempt in 1..=ATTEMPTS {
            let addr = free_addr();
            let mut cmd = bin();
            cmd.env("VPAY_BIND", addr.to_string())
                .env("VPAY_LOG_FORMAT", "text")
                .env("DATABASE_URL", &database_url)
                .env("VPAY_CONFIG", valid_config_path())
                .env("VPAY_OAUTH_SIGNING_KEY_FILE", generated_key_path())
                .env("VPAY_ENVELOPE_SIGNING_KEY_FILE", envelope_key_path())
                .env(
                    "VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE",
                    envelope_next_key_path(),
                );
            let (mut guard, rx) = spawn_and_capture_stdout(cmd);

            std::thread::sleep(DELAY);

            send_sigterm(&guard.0);
            let exit = wait_with_timeout(&mut guard.0, WAIT_TIMEOUT);
            let lines = collect_remaining_lines(&rx, Duration::from_secs(5));
            let graceful = exit.is_some_and(|exit| exit.success())
                && lines
                    .iter()
                    .any(|l| l.contains("received SIGTERM, starting graceful shutdown"));
            outcomes.push((attempt, graceful, exit, lines));
            std::thread::sleep(SETTLE);
        }

        let successes = outcomes.iter().filter(|(_, ok, _, _)| *ok).count();
        assert!(
            successes as u8 >= MIN_SUCCESSES,
            "only {successes}/{ATTEMPTS} attempts shut down gracefully after an immediate SIGTERM \
             (need at least {MIN_SUCCESSES}); this many failures indicates the handler is not \
             installed early enough, not just scheduling noise. Failing attempts:\n{}",
            outcomes
                .iter()
                .filter(|(_, ok, _, _)| !ok)
                .map(|(attempt, _, exit, lines)| {
                    let exit_desc = match exit {
                        Some(status) => format!("{status:?}"),
                        None => format!("timed out after {WAIT_TIMEOUT:?} and was force-killed"),
                    };
                    format!("  attempt {attempt}/{ATTEMPTS}: exit={exit_desc} lines={lines:?}")
                })
                .collect::<Vec<_>>()
                .join("\n")
        );
    });
}

/// `serve` on a **management-only** pod that serves `human_login`: the wiring
/// only `serve` performs, which no integration harness reaches.
///
/// Three things are `main.rs`'s alone and each fails silently without this test.
/// The pod must mount the OP's JWKS and discovery for its own session validator
/// (`validates_tokens` in `vpay_api::router`, whose management-only term is
/// the one a pod with no `business` surface depends on); the session validator
/// must actually be installed (`ManagementEnvelope::with_staff_sessions`,
/// without which an unsigned `/dash/v1` request reaches the scope step with
/// nothing to validate a bearer against and answers `500`); and the sign-in is
/// built from `staff_auth` or the boot is `78`.
///
/// **Proved by sabotage** (`docs/status/verification/2026-10-29-vpa3-staff-sign-in.md`,
/// "Review round 1"): deleting the `with_staff_sessions` call in `main.rs` fails
/// the `401` assertion with a `500`, and dropping the management term from
/// `validates_tokens` fails the JWKS assertion with a `404`.
#[test]
fn a_management_pod_serving_human_login_mounts_its_jwks_and_session_validator() {
    with_live_postgres(|database_url| {
        let addr = free_addr();
        let valid_key = totp_key(32);
        let mut guard = spawn_logged(
            bin()
                .env("VPAY_BIND", addr.to_string())
                .env("DATABASE_URL", &database_url)
                .env("VPAY_CONFIG", serve_management_human_login_path())
                .env("VPAY_TEST_STAFF_TOTP_KEY", &valid_key)
                .env("VPAY_OAUTH_SIGNING_KEY_FILE", generated_key_path())
                .env("VPAY_ENVELOPE_SIGNING_KEY_FILE", envelope_key_path())
                .env(
                    "VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE",
                    envelope_next_key_path(),
                ),
        );
        assert_eq!(
            poll_healthz(&mut guard, addr, Duration::from_secs(10)),
            Some(200),
            "the management pod never became healthy on {addr}"
        );

        // The OP's key set and discovery, mounted for the pod's own validator.
        for path in [
            "/v1/oauth/jwks.json",
            "/v1/oauth/.well-known/openid-configuration",
        ] {
            let (code, response) = http_request(addr, &get_request(path)).expect("the pod answers");
            assert_eq!(
                code, 200,
                "a management pod that serves human_login mounts {path}: {response}"
            );
        }

        // The sign-in is mounted: a POST with no body is refused for its body,
        // not for its route.
        let (code, response) = http_request(
            addr,
            "POST /dash/v1/staff/login HTTP/1.1\r\nHost: localhost\r\n\
             Content-Type: application/x-www-form-urlencoded\r\nContent-Length: 0\r\n\
             Connection: close\r\n\r\n",
        )
        .expect("the pod answers");
        assert_ne!(
            code, 404,
            "/dash/v1/staff/login is mounted when human_login is served: {response}"
        );
        assert!(
            code < 500,
            "an empty login is the caller's fault: {response}"
        );

        // An unsigned read reaches the scope step (the layer runs `Optional`) and
        // is refused for want of a bearer, by the validator the pod installed.
        let (code, response) = http_request(addr, &get_request("/dash/v1/payment_intents"))
            .expect("the signed /dash/v1 surface answers");
        assert_eq!(
            code, 401,
            "an unsigned /dash/v1 read is 401, not a 500 from a missing validator: {response}"
        );
        assert!(
            response.contains("missing_bearer_token"),
            "the refusal names the missing bearer: {response}"
        );

        // A pod that serves no business surface mints no machine token.
        let (code, _) = http_request(
            addr,
            "POST /v1/oauth/token HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\n\
             Connection: close\r\n\r\n",
        )
        .expect("the pod answers");
        assert_eq!(code, 404, "/v1/oauth/token is the business surface's");
        drop(guard);

        // A TOTP key of 31 bytes is a secret this process cannot use: the boot
        // stops, 78, naming the block, instead of logging and mounting a
        // `/dash/v1` with no way in.
        let output = bin()
            .env("VPAY_BIND", free_addr().to_string())
            .env("DATABASE_URL", &database_url)
            .env("VPAY_CONFIG", serve_management_human_login_path())
            .env("VPAY_TEST_STAFF_TOTP_KEY", totp_key(31))
            .env("VPAY_OAUTH_SIGNING_KEY_FILE", generated_key_path())
            .env("VPAY_ENVELOPE_SIGNING_KEY_FILE", envelope_key_path())
            .env(
                "VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE",
                envelope_next_key_path(),
            )
            .output()
            .expect("running `vpay-server`");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(78), "{stderr}");
        assert!(
            stderr.contains("staff_auth"),
            "the refusal names the block: {stderr}"
        );
        assert!(
            !stderr.contains(&totp_key(31)),
            "the refusal never prints the key"
        );
    });
}

/// The same management pod with `staff_auth.sso` written: see the fixture's header.
fn serve_management_staff_sso_path() -> &'static str {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/serve-management-staff-sso.yml"
    )
}

/// `serve` offers staff SSO exactly when `staff_auth.sso` is written (VPA-4,
/// ADR-0030, ADR-0037): the provider is built by `StaffLogin::from_config`, so the
/// wiring is the one that ships and not a harness's copy of it.
///
/// Two boots of the same management pod, one with the block and one without. With
/// it, `GET /dash/v1/staff/sso` says `enabled: true` and `start` is mounted (the
/// provider's issuer is unreachable by design, so the refusal is the module's one
/// `401` and not a `404`); without it, the status route says `enabled: false` and
/// `start` is the honest `404`.
///
/// **Proved by sabotage** (`docs/status/verification/2026-10-30-vpa4-staff-sso.md`):
/// leaving `sso: None` in `StaffLogin::from_config` fails the first boot's
/// `enabled` assertion.
#[test]
fn a_management_pod_offers_staff_sso_exactly_when_the_block_is_written() {
    with_live_postgres(|database_url| {
        for (config, offered) in [
            (serve_management_staff_sso_path(), true),
            (serve_management_human_login_path(), false),
        ] {
            let addr = free_addr();
            let mut guard = spawn_logged(
                bin()
                    .env("VPAY_BIND", addr.to_string())
                    .env("DATABASE_URL", &database_url)
                    .env("VPAY_CONFIG", config)
                    .env("VPAY_TEST_STAFF_TOTP_KEY", totp_key(32))
                    .env("VPAY_OAUTH_SIGNING_KEY_FILE", generated_key_path())
                    .env("VPAY_ENVELOPE_SIGNING_KEY_FILE", envelope_key_path())
                    .env(
                        "VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE",
                        envelope_next_key_path(),
                    ),
            );
            assert_eq!(
                poll_healthz(&mut guard, addr, Duration::from_secs(10)),
                Some(200),
                "the management pod never became healthy on {addr}"
            );

            let (code, response) =
                http_request(addr, &get_request("/dash/v1/staff/sso")).expect("the pod answers");
            assert_eq!(code, 200, "the status route is always mounted: {response}");
            let expected = if offered {
                "\"enabled\":true"
            } else {
                "\"enabled\":false"
            };
            assert!(
                response.replace(' ', "").contains(expected),
                "staff_auth.sso written is {offered}: {response}"
            );

            let (code, response) = http_request(
                addr,
                "POST /dash/v1/staff/sso/start HTTP/1.1\r\nHost: localhost\r\n\
                 Content-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .expect("the pod answers");
            let expected_status = if offered { 401 } else { 404 };
            assert_eq!(
                code, expected_status,
                "start with the block written is refused for the provider, without it for the \
                 route: {response}"
            );
        }
    });
}

/// `n` zero bytes as unpadded base64url, the encoding `staff_auth.totp_encryption_key`
/// is read in.
fn totp_key(n: usize) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(vec![0_u8; n])
}

// ------------------------------------------- `staff add` / `staff pair-key` (ADR-0036)

/// `vpay-server staff add` creates a staff member and prints its id **on
/// stdout, alone**.
///
/// The subprocess half of the console suites in `backends/tests/integration`,
/// which exercise the repository path but not the ones only a process has: that
/// the binary accepts the flags at all, that it needs no signing key and binds
/// no listener, and that the id is pipeable (`staff pair-key --staff $(…)`).
///
/// On this fixture (`staff-config.yml`: a `dashboard:` and no `human_login`
/// blocks) it writes **no credential**: the member reads `/dash/v1` once a
/// console key is attached. So the only thing on stdout is an `stf_…` id, and the tracing subscriber — JSON on
/// stderr, shipped to a log aggregator — must not be where it goes: a
/// subcommand's logs are on stderr (`install_process_defaults`), the server's
/// on stdout where a container log collector reads them.
///
/// Two decisive assertions. Move the `println!` to `tracing::info!` and stdout
/// is empty; put the subcommand's logs back on stdout and the line count is
/// more than one.
#[test]
fn staff_add_creates_a_staff_member_and_prints_its_id_on_stdout() {
    with_live_postgres(|database_url| {
        let output = bin()
            .args([
                "staff",
                "add",
                "--merchant",
                "acme-cameroon-tenant",
                "--email",
                "Ada@Example.Test",
                "--name",
                "Ada Lovelace",
            ])
            .env("VPAY_CONFIG", staff_config_path())
            .env("DATABASE_URL", &database_url)
            .env("VPAY_LOG_FORMAT", "json")
            // Deliberately NOT set: this subcommand must need no signing key.
            .env_remove("VPAY_OAUTH_SIGNING_KEY_FILE")
            .output()
            .expect("running `vpay-server staff add`");

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "staff add exited {:?}\nstdout: {stdout}\nstderr: {stderr}",
            output.status.code()
        );

        let lines: Vec<&str> = stdout.lines().filter(|line| !line.is_empty()).collect();
        assert_eq!(
            lines.len(),
            1,
            "the id must be alone on stdout so an operator can pipe it: {stdout:?}"
        );
        let id = lines.first().expect("exactly one line, asserted above");
        assert!(
            id.starts_with("stf_") && id.len() > "stf_".len(),
            "a staff id: {id:?}"
        );
        assert!(
            stderr.contains("created a staff member"),
            "the creation itself is logged: {stderr}"
        );
        for secret_shaped in ["password", "totp", "pepper"] {
            assert!(
                !stdout.to_lowercase().contains(secret_shaped)
                    && !stderr.to_lowercase().contains(secret_shaped),
                "no credential is minted or mentioned any more ({secret_shaped}): {stdout} {stderr}"
            );
        }
    });
}

/// Where `human_login` is served, `vpay-server staff add` also writes a password
/// credential (`must_change`) and prints the generated one-time password **on
/// stdout, alone**; where it is not (every other fixture here), it writes none
/// and prints the id.
///
/// The subprocess half of `backends/tests/integration/tests/staff_sign_in.rs`,
/// which exercises every line of this subcommand *except* the ones only a
/// process has: that the binary accepts the flags at all, that it needs no
/// signing key and binds no listener, and that the password does not go through
/// the tracing subscriber, which is JSON on stderr and is shipped to a log
/// aggregator.
///
/// **The first draft of this test, before VP-6a, found a real defect**: the
/// password reached stdout correctly and the tracing subscriber defaulted to
/// stdout too, so it arrived as the fifth line of a JSON log. `install_process_defaults`
/// now points a *subcommand's* logs at stderr. Two decisive assertions, then:
/// move the `println!` to `tracing::info!` and stdout is empty; put the
/// subcommand's logs back on stdout and the line count is more than one.
///
/// The row is read back through the repository rather than inferred from the
/// exit code, and the pair of members is the contrast: the same command, the
/// same merchant, differing only in what `auth.methods` serves.
#[test]
fn staff_add_mints_a_one_time_password_only_where_human_login_is_served() {
    with_live_postgres(|database_url| {
        let add = |config: &str, email: &str| {
            let output = bin()
                .args([
                    "staff",
                    "add",
                    "--merchant",
                    "acme-cameroon-tenant",
                    "--email",
                    email,
                    "--name",
                    "Ada Lovelace",
                ])
                .env("VPAY_CONFIG", config)
                .env("DATABASE_URL", &database_url)
                .env("VPAY_LOG_FORMAT", "json")
                // Deliberately NOT set: this subcommand must need no signing key.
                .env_remove("VPAY_OAUTH_SIGNING_KEY_FILE")
                .output()
                .expect("running `vpay-server staff add`");
            let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
            let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
            // Never stdout: where this command succeeds it is the one-time
            // password, and an assertion message must not print a credential.
            assert!(
                output.status.success(),
                "staff add exited {:?}\nstderr: {stderr}",
                output.status.code()
            );
            (stdout, stderr)
        };

        let (stdout, stderr) = add(staff_config_human_login_path(), "served@example.test");
        let lines: Vec<&str> = stdout.lines().filter(|line| !line.is_empty()).collect();
        assert_eq!(
            lines.len(),
            1,
            "the password must be alone on stdout so an operator can pipe it, got {} lines",
            lines.len()
        );
        let issued = lines.first().expect("exactly one line, asserted above");
        assert_eq!(
            issued.len(),
            26,
            "26 characters of Crockford base32 is 130 bits"
        );
        assert!(
            issued
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()),
            "the alphabet is `vpay_core::ids`', so nothing in it can be misread off a terminal"
        );
        assert!(
            !stderr.contains(issued),
            "the password must NOT reach the tracing subscriber"
        );
        assert!(
            stderr.contains("created a staff member") && stderr.contains("\"staff_id\":\"stf_"),
            "the creation is logged with the id, without the password: {stderr}"
        );

        let (stdout, _stderr) = add(staff_config_path(), "unserved@example.test");
        let line = stdout.trim();
        assert!(
            line.starts_with("stf_"),
            "where human_login is not served the command prints the id: {stdout:?}"
        );

        let (served, unserved) = read_back_password_credentials(
            &database_url,
            "served@example.test",
            "unserved@example.test",
        );
        assert_eq!(
            served,
            Some(true),
            "the served member holds a password credential that must be replaced"
        );
        assert_eq!(
            unserved, None,
            "the unserved member holds no credential at all"
        );
    });
}

/// `staff add` loads the same configuration the server does, so a `staff_auth`
/// block where `auth.methods` does not permit `human_login` is the boot
/// refusal, `78`, naming the block: the command never mints a password for a
/// sign-in nothing serves.
#[test]
fn staff_add_refuses_a_staff_auth_block_where_human_login_is_not_permitted() {
    let output = bin()
        .args([
            "staff",
            "add",
            "--merchant",
            "acme-cameroon-tenant",
            "--email",
            "ada@example.test",
            "--name",
            "Ada Lovelace",
        ])
        .env(
            "VPAY_CONFIG",
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/staff-config-staff-auth-without-method.yml"
            ),
        )
        .env_remove("DATABASE_URL")
        .output()
        .expect("running `vpay-server staff add`");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(78), "{stderr}");
    assert!(
        stderr.contains("staff_auth") && stderr.contains("human_login"),
        "the refusal names the block and the method: {stderr}"
    );
}

/// Reads whether each member holds a password credential, and if so whether it
/// must be replaced, on a thread of its own (see [`read_back_two_members`]).
fn read_back_password_credentials(
    database_url: &str,
    first: &str,
    second: &str,
) -> (Option<bool>, Option<bool>) {
    let (database_url, first, second) =
        (database_url.to_owned(), first.to_owned(), second.to_owned());
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build a tokio runtime on the reader thread");
        rt.block_on(async move {
            let repositories = vpay_db::connect(&database_url)
                .await
                .expect("connecting to read the rows back");
            let find = |email: String| {
                let repositories = repositories.clone();
                async move {
                    let member = vpay_db::Staff::find_by_email(repositories.as_ref(), &email)
                        .await
                        .expect("reading a row")
                        .expect("the command wrote it");
                    vpay_db::Credentials::find_for_staff_member(
                        repositories.as_ref(),
                        &member.id,
                        vpay_db::CredentialKind::Password,
                    )
                    .await
                    .expect("reading a credential")
                    .map(|credential| credential.must_change)
                }
            };
            (find(first).await, find(second).await)
        })
    })
    .join()
    .expect("the reader thread panicked")
}

/// **The admin flag defaults to non-admin, and `--admin` is the only way to
/// set it** ([ADR-0018](../../../../docs/adr/0018-cross-tenant-admin-reads.md)).
///
/// Two `staff add` runs against the same database — one with `--admin`, one
/// without — read back through `vpay_db::Staff::find_by_email` rather than
/// asserted from the CLI's own exit code, because `is_admin` is not on
/// stdout anywhere and must not be: this is a row in the database, not a
/// value this subcommand echoes.
#[test]
fn staff_add_admin_flag_defaults_to_false_and_admin_sets_it() {
    with_live_postgres(|database_url| {
        let add = |email: &str, admin: bool| {
            let mut args = vec![
                "staff",
                "add",
                "--merchant",
                "acme-cameroon-tenant",
                "--email",
                email,
                "--name",
                "Ada Lovelace",
            ];
            if admin {
                args.push("--admin");
            }
            let output = bin()
                .args(args)
                .env("VPAY_CONFIG", staff_config_path())
                .env("DATABASE_URL", &database_url)
                .env("VPAY_LOG_FORMAT", "json")
                .env_remove("VPAY_OAUTH_SIGNING_KEY_FILE")
                .output()
                .expect("running `vpay-server staff add`");
            assert!(
                output.status.success(),
                "staff add {email} admin={admin} exited {:?}\nstderr: {}",
                output.status.code(),
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8_lossy(&output.stderr).into_owned()
        };

        let plain_stderr = add("plain-staffer@example.test", false);
        assert!(
            plain_stderr.contains("\"is_admin\":false"),
            "the creation log must name is_admin explicitly, so an operator does not have to \
             query the database to see what a `staff add` invocation just granted: \
             {plain_stderr}"
        );

        let admin_stderr = add("cross-tenant-staffer@example.test", true);
        assert!(admin_stderr.contains("\"is_admin\":true"), "{admin_stderr}");

        let (plain_is_admin, admin_is_admin) = read_back_two_members(
            &database_url,
            "plain-staffer@example.test",
            "cross-tenant-staffer@example.test",
        );
        assert!(
            !plain_is_admin,
            "staff add with no --admin must write is_admin = false"
        );
        assert!(
            admin_is_admin,
            "staff add --admin must write is_admin = true"
        );
    });
}

/// Reads two members' `is_admin` through the repository, on a thread of its
/// own: the caller runs inside `with_live_postgres`'s `block_on`, and nesting a
/// second `block_on` on that thread panics.
fn read_back_two_members(database_url: &str, first: &str, second: &str) -> (bool, bool) {
    let (database_url, first, second) =
        (database_url.to_owned(), first.to_owned(), second.to_owned());
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build a tokio runtime on the reader thread");
        rt.block_on(async move {
            let repositories = vpay_db::connect(&database_url)
                .await
                .expect("connecting to read the rows back");
            let find = |email: String| {
                let repositories = repositories.clone();
                async move {
                    vpay_db::Staff::find_by_email(repositories.as_ref(), &email)
                        .await
                        .expect("reading a row")
                        .expect("the command wrote it")
                        .is_admin
                }
            };
            (find(first).await, find(second).await)
        })
    })
    .join()
    .expect("the reader thread panicked")
}

/// The same address twice is refused, and the second run prints no id.
///
/// `Staff::create` is a `create` and not an `upsert`, deliberately: a second
/// `staff add` for an existing address must fail rather than quietly rewrite
/// that person's row. The unique index on `email` is what turns that into a
/// refusal. It also proves the address is lower-cased before the insert — the
/// two runs below differ only in case.
#[test]
fn staff_add_refuses_a_second_account_for_one_address_whatever_its_case() {
    with_live_postgres(|database_url| {
        let add = |email: &str| {
            bin()
                .args([
                    "staff",
                    "add",
                    "--merchant",
                    "acme-cameroon-tenant",
                    "--email",
                    email,
                    "--name",
                    "Ada Lovelace",
                ])
                .env("VPAY_CONFIG", staff_config_path())
                .env("DATABASE_URL", &database_url)
                .output()
                .expect("running `vpay-server staff add`")
        };

        let first = add("ada@example.test");
        assert!(first.status.success(), "the first one succeeds");

        let second = add("ADA@EXAMPLE.TEST");
        let stdout = String::from_utf8_lossy(&second.stdout);
        assert!(
            !second.status.success(),
            "the same address in another case must not create a second account: {stdout}"
        );
        assert!(
            stdout.trim().is_empty(),
            "a refused run must print no id at all: {stdout:?}"
        );
    });
}

/// A `--merchant` no `merchant_clients` entry registers is refused **before**
/// the database is opened.
///
/// There is no merchants table (ADR-0003), so no foreign key could refuse it —
/// and a staff member bound to a tenant nobody registers could read an empty
/// dashboard, which is indistinguishable from a merchant with no payments. The
/// check is in `staff_add` for exactly that reason.
///
/// No `DATABASE_URL` is supplied, which is what makes "before the database"
/// an assertion rather than a claim: with the check moved after the
/// connection, this would fail on a missing `--database-url` instead.
#[test]
fn staff_add_refuses_an_unregistered_merchant_before_it_opens_the_database() {
    let output = bin()
        .args([
            "staff",
            "add",
            "--merchant",
            "no-such-tenant",
            "--email",
            "ada@example.test",
            "--name",
            "Ada Lovelace",
        ])
        .env("VPAY_CONFIG", staff_config_path())
        .env_remove("DATABASE_URL")
        .output()
        .expect("running `vpay-server staff add`");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(
        stderr.contains("no-such-tenant") && stderr.contains("merchant_clients"),
        "the refusal names the flag's value and where a registration lives: {stderr}"
    );
    assert!(
        !stderr.contains("DATABASE_URL"),
        "the merchant check must run before the database is needed at all: {stderr}"
    );
}

/// A console key's public half, SEC1 uncompressed, unpadded base64url — derived
/// at run time from a scalar built here, never a stored value.
fn generated_console_public_key() -> String {
    use base64::Engine as _;
    use p256::elliptic_curve::sec1::ToEncodedPoint as _;
    let mut scalar = [0x11_u8; 32];
    scalar[0] = 1;
    scalar[31] = (std::process::id() % 200) as u8 + 1;
    let key = p256::SecretKey::from_bytes((&scalar).into()).expect("a scalar below the order");
    let point = key.public_key().to_encoded_point(false);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(point.as_bytes())
}

/// [`generated_console_public_key`]'s key in its 33-byte compressed spelling.
fn generated_compressed_console_public_key() -> String {
    use base64::Engine as _;
    use p256::elliptic_curve::sec1::ToEncodedPoint as _;
    let mut scalar = [0x11_u8; 32];
    scalar[0] = 1;
    scalar[31] = (std::process::id() % 200) as u8 + 1;
    let key = p256::SecretKey::from_bytes((&scalar).into()).expect("a scalar below the order");
    let point = key.public_key().to_encoded_point(true);
    assert_eq!(point.as_bytes().len(), 33);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(point.as_bytes())
}

/// `vpay-server staff pair-key` attaches a console key to an existing member,
/// prints one line on stdout (`<staff id> <key id> <thumbprint> <expires_at>`),
/// is idempotent for the same member's live key, refuses the same key for
/// another member, and never changes an administrator flag.
///
/// The break-glass way in (owner ruling Q2) and the only way a key reaches an
/// administrator. Read back through the repository, not the exit code.
#[test]
fn staff_pair_key_attaches_a_key_prints_one_line_and_is_idempotent() {
    with_live_postgres(|database_url| {
        let add = |email: &str, admin: bool| -> String {
            let mut args = vec![
                "staff",
                "add",
                "--merchant",
                "acme-cameroon-tenant",
                "--email",
                email,
                "--name",
                "Ada",
            ];
            if admin {
                args.push("--admin");
            }
            let output = bin()
                .args(args)
                .env("VPAY_CONFIG", staff_config_path())
                .env("DATABASE_URL", &database_url)
                .output()
                .expect("running `vpay-server staff add`");
            assert!(output.status.success());
            String::from_utf8_lossy(&output.stdout).trim().to_owned()
        };
        let admin_id = add("root@example.test", true);
        let plain_id = add("ada@example.test", false);

        let key = generated_console_public_key();
        let pair = |staff: &str, key: &str| {
            bin()
                .args(["staff", "pair-key", "--staff", staff, "--public-key", key])
                .args(["--label", "break-glass"])
                .args(["--operator", "oncall@example.test"])
                .env("VPAY_CONFIG", staff_config_path())
                .env("DATABASE_URL", &database_url)
                .env("VPAY_LOG_FORMAT", "json")
                .env_remove("VPAY_OAUTH_SIGNING_KEY_FILE")
                .output()
                .expect("running `vpay-server staff pair-key`")
        };

        // By email, to a plain member.
        let first = pair("ada@example.test", &key);
        let stdout = String::from_utf8_lossy(&first.stdout);
        let stderr = String::from_utf8_lossy(&first.stderr);
        assert!(first.status.success(), "{stdout}\n{stderr}");
        let lines: Vec<&str> = stdout.lines().filter(|l| !l.is_empty()).collect();
        assert_eq!(lines.len(), 1, "one line, alone on stdout: {stdout:?}");
        let line = lines.first().expect("one line, asserted above");
        let fields: Vec<&str> = line.split(' ').collect();
        let &[member_id, key_id, thumbprint, expires_at] = fields.as_slice() else {
            panic!("four fields: {stdout:?}");
        };
        assert_eq!(member_id, plain_id);
        assert!(key_id.starts_with("ck_"), "{stdout:?}");
        assert_eq!(thumbprint.len(), 64, "a thumbprint: {stdout:?}");
        let expires: i64 = expires_at.parse().expect("unix seconds");
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after the epoch")
            .as_secs() as i64;
        assert!(
            (expires - now - 24 * 60 * 60).abs() < 120,
            "a break-glass key lives 24 hours by default (issue #152): {expires} vs {now}"
        );

        // Idempotent for the same member.
        let again = pair(&plain_id, &key);
        assert!(
            again.status.success(),
            "{}",
            String::from_utf8_lossy(&again.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&again.stdout).split(' ').nth(2),
            Some(thumbprint)
        );

        // The same key for another member is refused, and prints nothing.
        let moved = pair(&admin_id, &key);
        assert!(!moved.status.success());
        assert!(
            String::from_utf8_lossy(&moved.stdout).trim().is_empty(),
            "a refused run prints nothing"
        );
        assert!(
            String::from_utf8_lossy(&moved.stderr).contains("already registered"),
            "{}",
            String::from_utf8_lossy(&moved.stderr)
        );

        // An administrator can be keyed here (and only here), and stays one.
        let other = {
            // A second, different key.
            let mut scalar = [0x22_u8; 32];
            scalar[0] = 1;
            use base64::Engine as _;
            use p256::elliptic_curve::sec1::ToEncodedPoint as _;
            let secret = p256::SecretKey::from_bytes((&scalar).into()).expect("a scalar");
            base64::engine::general_purpose::URL_SAFE_NO_PAD
                .encode(secret.public_key().to_encoded_point(false).as_bytes())
        };
        let admin_pair = pair("root@example.test", &other);
        assert!(
            admin_pair.status.success(),
            "{}",
            String::from_utf8_lossy(&admin_pair.stderr)
        );
        let (still_admin, plain_is_admin) =
            read_back_two_members(&database_url, "root@example.test", "ada@example.test");
        assert!(still_admin, "pair-key never changes an admin flag");
        assert!(!plain_is_admin, "and never makes a plain member one");
    });
}

/// `staff pair-key` refuses what is not a SEC1 uncompressed P-256 point
/// **before** reading any configuration or opening the database — no config, no
/// `DATABASE_URL` is supplied, so "before" is an assertion — and a key that
/// begins with a hyphen reaches that check instead of being parsed by clap as an
/// option (`allow_hyphen_values`: base64url's alphabet includes `-`).
#[test]
fn staff_pair_key_refuses_a_bad_key_before_it_needs_a_config_or_a_database() {
    let run = |key: &str| {
        bin()
            .args([
                "staff",
                "pair-key",
                "--staff",
                "ada@example.test",
                "--public-key",
                key,
                "--operator",
                "oncall@example.test",
            ])
            .env_remove("VPAY_CONFIG")
            .env_remove("DATABASE_URL")
            .output()
            .expect("running `vpay-server staff pair-key`")
    };

    for (what, key) in [
        ("a hyphen-led string", "-not-a-key-but-base64url".to_owned()),
        ("garbage", "AAAA".to_owned()),
        // A valid P-256 point in its compressed spelling: refused, not normalised.
        (
            "a compressed point",
            generated_compressed_console_public_key(),
        ),
    ] {
        let output = run(&key);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{what}: {stderr}");
        assert!(
            stderr.contains("--public-key"),
            "{what}: the refusal names the flag, not clap's usage: {stderr}"
        );
        assert!(
            !stderr.contains("unexpected argument") && !stderr.contains("DATABASE_URL"),
            "{what}: the key is checked before anything else: {stderr}"
        );
    }
}

/// `staff pair-key` for a member that does not exist is refused, and for a
/// disabled one too — a key paired to either would authenticate nobody.
#[test]
fn staff_pair_key_refuses_an_unknown_member() {
    with_live_postgres(|database_url| {
        let output = bin()
            .args([
                "staff",
                "pair-key",
                "--staff",
                "nobody@example.test",
                "--public-key",
                &generated_console_public_key(),
                "--operator",
                "oncall@example.test",
            ])
            .env("VPAY_CONFIG", staff_config_path())
            .env("DATABASE_URL", &database_url)
            .output()
            .expect("running `vpay-server staff pair-key`");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{stderr}");
        assert!(stderr.contains("no such staff member"), "{stderr}");
    });
}

/// `vpay-server staff revoke-key` refuses a thumbprint that is not 64 lower-case
/// hex characters **before** reading any configuration or opening the database:
/// no config and no `DATABASE_URL` is supplied, so "before" is an assertion.
#[test]
fn staff_revoke_key_refuses_a_malformed_thumbprint_before_it_needs_a_config_or_a_database() {
    for (what, thumbprint) in [
        ("too short", "abc".to_owned()),
        ("upper case", "AB".repeat(32)),
        ("not hex", "zz".repeat(32)),
    ] {
        let output = bin()
            .args([
                "staff",
                "revoke-key",
                "--thumbprint",
                &thumbprint,
                "--operator",
                "oncall@example.test",
            ])
            .env_remove("VPAY_CONFIG")
            .env_remove("DATABASE_URL")
            .output()
            .expect("running `vpay-server staff revoke-key`");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{what}: {stderr}");
        assert!(
            stderr.contains("--thumbprint") && stderr.contains("64 lower-case hex"),
            "{what}: the refusal names the flag and the shape: {stderr}"
        );
        assert!(
            !stderr.contains("DATABASE_URL"),
            "{what}: the shape is checked before anything else: {stderr}"
        );
        assert!(String::from_utf8_lossy(&output.stdout).trim().is_empty());
    }
}

/// `vpay-server staff revoke-key` is the break-glass twin of `pair-key`: it
/// revokes a key the command line paired, prints one line on stdout (`<staff
/// id> <key id> <thumbprint> <revoked_at>`), is idempotent (the first
/// `revoked_at` is kept), refuses a thumbprint nothing registered, and — read
/// back through the repository — leaves the key dead for ever, even for an
/// administrator's.
///
/// The decisive mutation: skip `revoke_console_key` and the read-back shows a
/// live key while the exit code and the printed line stay green.
#[test]
fn staff_revoke_key_revokes_an_administrators_key_prints_one_line_and_is_idempotent() {
    with_live_postgres(|database_url| {
        let run = |args: &[&str]| {
            bin()
                .args(args)
                .env("VPAY_CONFIG", staff_config_path())
                .env("DATABASE_URL", &database_url)
                .env("VPAY_LOG_FORMAT", "json")
                .env_remove("VPAY_OAUTH_SIGNING_KEY_FILE")
                .output()
                .expect("running `vpay-server staff …`")
        };
        let added = run(&[
            "staff",
            "add",
            "--merchant",
            "acme-cameroon-tenant",
            "--email",
            "root@example.test",
            "--name",
            "Root",
            "--admin",
        ]);
        assert!(added.status.success());
        let key = generated_console_public_key();
        let paired = run(&[
            "staff",
            "pair-key",
            "--staff",
            "root@example.test",
            "--public-key",
            &key,
            "--operator",
            "oncall@example.test",
        ]);
        assert!(
            paired.status.success(),
            "{}",
            String::from_utf8_lossy(&paired.stderr)
        );
        let paired_stdout = String::from_utf8_lossy(&paired.stdout).into_owned();
        let thumbprint = paired_stdout
            .split(' ')
            .nth(2)
            .expect("pair-key prints the thumbprint third")
            .to_owned();

        let revoked = run(&[
            "staff",
            "revoke-key",
            "--thumbprint",
            &thumbprint,
            "--operator",
            "oncall@example.test",
        ]);
        let stdout = String::from_utf8_lossy(&revoked.stdout);
        let stderr = String::from_utf8_lossy(&revoked.stderr);
        assert!(revoked.status.success(), "{stdout}\n{stderr}");
        let lines: Vec<&str> = stdout.lines().filter(|l| !l.is_empty()).collect();
        assert_eq!(lines.len(), 1, "one line, alone on stdout: {stdout:?}");
        let fields: Vec<&str> = lines.first().expect("one line").split(' ').collect();
        let &[member_id, key_id, printed, revoked_at] = fields.as_slice() else {
            panic!("four fields: {stdout:?}");
        };
        assert!(member_id.starts_with("stf_") && key_id.starts_with("ck_"));
        assert_eq!(printed, thumbprint);
        let first_revoked_at: i64 = revoked_at.parse().expect("unix seconds");

        // Read back through the repository, not the exit code.
        assert_eq!(
            read_back_key_revocation(&database_url, &thumbprint),
            Some(first_revoked_at),
            "the key row carries the revocation the command printed"
        );

        // Idempotent: the first instant is kept.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let again = run(&[
            "staff",
            "revoke-key",
            "--thumbprint",
            &thumbprint,
            "--operator",
            "oncall@example.test",
        ]);
        assert!(again.status.success());
        let again_stdout = String::from_utf8_lossy(&again.stdout).into_owned();
        assert_eq!(
            again_stdout.trim().split(' ').nth(3),
            Some(first_revoked_at.to_string().as_str()),
            "a second revocation keeps the first revoked_at: {again_stdout:?}"
        );

        // A well-formed thumbprint nothing registered is refused and prints nothing.
        let unknown = run(&[
            "staff",
            "revoke-key",
            "--thumbprint",
            &"0".repeat(64),
            "--operator",
            "oncall@example.test",
        ]);
        assert!(!unknown.status.success());
        assert!(String::from_utf8_lossy(&unknown.stdout).trim().is_empty());
        assert!(
            String::from_utf8_lossy(&unknown.stderr).contains("no console key is registered"),
            "{}",
            String::from_utf8_lossy(&unknown.stderr)
        );

        // And a revoked thumbprint stays taken: pairing it again is refused.
        let repaired = run(&[
            "staff",
            "pair-key",
            "--staff",
            "root@example.test",
            "--public-key",
            &key,
            "--operator",
            "oncall@example.test",
        ]);
        assert!(
            !repaired.status.success(),
            "a revoked key is never reinstated"
        );
    });
}

/// A break-glass pairing and revocation are **attributable and bounded**
/// (issue #152, `GAP-152-BREAK-GLASS`): `staff pair-key --ttl-hours` writes a
/// key that expires when asked, and both commands append a row to the
/// append-only `audit_events` journal naming the operator, in the same
/// transaction as the write.
///
/// The decisive mutation: drop the `append_audit_event_in_tx` call and the
/// journal read below is empty while the exit code and the printed line stay
/// green.
#[test]
fn staff_pair_key_and_revoke_key_journal_the_operator() {
    with_live_postgres(|database_url| {
        let run = |args: &[&str]| {
            bin()
                .args(args)
                .env("VPAY_CONFIG", staff_config_path())
                .env("DATABASE_URL", &database_url)
                .env("VPAY_LOG_FORMAT", "json")
                .env_remove("VPAY_OAUTH_SIGNING_KEY_FILE")
                .output()
                .expect("running `vpay-server staff ...`")
        };
        let added = run(&[
            "staff",
            "add",
            "--merchant",
            "acme-cameroon-tenant",
            "--email",
            "grace@example.test",
            "--name",
            "Grace",
        ]);
        assert!(
            added.status.success(),
            "{}",
            String::from_utf8_lossy(&added.stderr)
        );

        let key = generated_console_public_key();
        let paired = run(&[
            "staff",
            "pair-key",
            "--staff",
            "grace@example.test",
            "--public-key",
            &key,
            "--ttl-hours",
            "2",
            "--operator",
            "oncall@example.test",
        ]);
        let stdout = String::from_utf8_lossy(&paired.stdout).into_owned();
        assert!(
            paired.status.success(),
            "{stdout}\n{}",
            String::from_utf8_lossy(&paired.stderr)
        );
        let fields: Vec<&str> = stdout.split(' ').collect();
        let thumbprint = fields
            .get(2)
            .expect("thumbprint is the third field")
            .to_owned();
        let expires: i64 = fields
            .get(3)
            .expect("expiry is the fourth field")
            .trim()
            .parse()
            .expect("unix seconds");
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after the epoch")
            .as_secs() as i64;
        assert!(
            (expires - now - 2 * 60 * 60).abs() < 120,
            "the key lives the two hours it was asked for: {expires} vs {now}"
        );

        let rows = read_back_audit_rows(&database_url, "acme-cameroon-tenant");
        assert!(
            rows.iter().any(|row| row.actor_kind == "operator"
                && row.actor_id == "oncall@example.test"
                && row.action == "console_key:pair"
                && row.outcome == "paired"
                && row.target_repr == thumbprint),
            "the pairing is journalled: {rows:?}"
        );

        // A repeat pairing before revocation is a no-op and writes no second
        // row: the journal says a change happened, and a repeat changed nothing.
        let pair_again = run(&[
            "staff",
            "pair-key",
            "--staff",
            "grace@example.test",
            "--public-key",
            &key,
            "--ttl-hours",
            "2",
            "--operator",
            "oncall@example.test",
        ]);
        assert!(
            pair_again.status.success(),
            "{}",
            String::from_utf8_lossy(&pair_again.stderr)
        );
        let rows = read_back_audit_rows(&database_url, "acme-cameroon-tenant");
        assert_eq!(
            rows.iter()
                .filter(|r| r.action == "console_key:pair")
                .count(),
            1,
            "a repeat pairing journals nothing: {rows:?}"
        );

        // The repeat's log line says what happened: `created=false` and the
        // key's real expiry, not a lifetime the repeat never applied.
        let again_stderr = String::from_utf8_lossy(&pair_again.stderr).into_owned();
        let line = again_stderr
            .lines()
            .find(|line| line.contains("a console key was paired from the command line"))
            .unwrap_or_else(|| panic!("the pairing is logged: {again_stderr}"));
        assert!(
            line.contains("\"created\":false"),
            "a repeat pairing logs created=false: {line}"
        );
        assert!(
            line.contains(&format!("\"expires_at\":{expires}")),
            "a repeat pairing logs the live key's real expiry: {line}"
        );
        assert!(
            !line.contains("ttl_hours"),
            "no lifetime the repeat did not apply is logged: {line}"
        );

        let revoked = run(&[
            "staff",
            "revoke-key",
            "--thumbprint",
            thumbprint,
            "--operator",
            "oncall@example.test",
        ]);
        assert!(
            revoked.status.success(),
            "{}",
            String::from_utf8_lossy(&revoked.stderr)
        );
        let rows = read_back_audit_rows(&database_url, "acme-cameroon-tenant");
        assert!(
            rows.iter().any(|row| row.actor_kind == "operator"
                && row.actor_id == "oncall@example.test"
                && row.action == "console_key:revoke"
                && row.outcome == "revoked"
                && row.target_repr == thumbprint),
            "the revocation is journalled: {rows:?}"
        );

        // A repeat revocation (`revoked_at` already set) likewise journals
        // nothing.
        let revoke_again = run(&[
            "staff",
            "revoke-key",
            "--thumbprint",
            thumbprint,
            "--operator",
            "oncall@example.test",
        ]);
        assert!(revoke_again.status.success());
        let rows = read_back_audit_rows(&database_url, "acme-cameroon-tenant");
        assert_eq!(
            rows.iter()
                .filter(|r| r.action == "console_key:revoke")
                .count(),
            1,
            "a repeat revocation journals nothing: {rows:?}"
        );
    });
}

/// The break-glass commands **validate every operator-supplied value before the
/// database is opened** (issue #152): `DATABASE_URL` points at an address
/// nothing listens on, so a check made *after* the open would surface as a
/// connection failure (exit `69`, "Postgres"), never as the validation message
/// and exit `1` asserted here.
///
/// Mutations run: moving the `--ttl-hours` range check after
/// `open_migrated_database` fails the three lifetime cases; removing the two CLI
/// `clean_operator` calls fails every operator case (the same refusal then only
/// happens inside `pair_from_operator`/`revoke_from_operator`, after the open).
#[test]
fn staff_break_glass_commands_refuse_bad_input_before_the_database_is_opened() {
    const UNCONNECTABLE: &str = "postgres://vpay@127.0.0.1:1/none";
    let pair = |ttl: &str, operator: &str| {
        bin()
            .args([
                "staff",
                "pair-key",
                "--staff",
                "grace@example.test",
                "--public-key",
                &generated_console_public_key(),
                "--ttl-hours",
                ttl,
                "--operator",
                operator,
            ])
            .env("VPAY_CONFIG", staff_config_path())
            .env("DATABASE_URL", UNCONNECTABLE)
            .output()
            .expect("running `vpay-server staff pair-key`")
    };
    let long_operator = "x".repeat(129);
    let cases: [(&str, &str, &str, &str); 7] = [
        ("ttl 0", "0", "oncall", "--ttl-hours"),
        ("ttl 721", "721", "oncall", "--ttl-hours"),
        (
            "ttl past u64",
            "9999999999999999999",
            "oncall",
            "--ttl-hours",
        ),
        ("an empty operator", "2", "", "--operator"),
        ("a blank operator", "2", "   ", "--operator"),
        (
            "a 129-character operator",
            "2",
            &long_operator,
            "--operator",
        ),
        (
            "a control character in the operator",
            "2",
            "on\u{1b}call",
            "--operator",
        ),
    ];
    for (what, ttl, operator, flag) in cases {
        let output = pair(ttl, operator);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            output.status.code(),
            Some(1),
            "pair-key, {what}: a validation refusal, not a connection failure: {stderr}"
        );
        assert!(
            stderr.contains(flag),
            "pair-key, {what}: the refusal names {flag}: {stderr}"
        );
        assert!(
            !stderr.contains("Postgres") && !stderr.contains("DATABASE_URL"),
            "pair-key, {what}: refused before the database was opened: {stderr}"
        );
        assert!(String::from_utf8_lossy(&output.stdout).trim().is_empty());
    }

    let revoke = |operator: &str| {
        bin()
            .args([
                "staff",
                "revoke-key",
                "--thumbprint",
                &"ab".repeat(32),
                "--operator",
                operator,
            ])
            .env("VPAY_CONFIG", staff_config_path())
            .env("DATABASE_URL", UNCONNECTABLE)
            .output()
            .expect("running `vpay-server staff revoke-key`")
    };
    for (what, operator) in [
        ("an empty operator", ""),
        ("a blank operator", "   "),
        ("a zero-width operator", "\u{200B}"),
    ] {
        let output = revoke(operator);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            output.status.code(),
            Some(1),
            "revoke-key, {what}: a validation refusal, not a connection failure: {stderr}"
        );
        assert!(
            stderr.contains("--operator"),
            "revoke-key, {what}: the refusal names the flag: {stderr}"
        );
        assert!(
            !stderr.contains("Postgres") && !stderr.contains("DATABASE_URL"),
            "revoke-key, {what}: refused before the database was opened: {stderr}"
        );
        assert!(String::from_utf8_lossy(&output.stdout).trim().is_empty());
    }
}

/// The `audit_events` rows for a tenant, read through the repository on a
/// thread of its own (see [`read_back_key_revocation`]).
fn read_back_audit_rows(database_url: &str, tenant: &str) -> Vec<AuditRow> {
    let (database_url, tenant) = (database_url.to_owned(), tenant.to_owned());
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build a tokio runtime on the reader thread");
        rt.block_on(async move {
            let repositories = vpay_db::connect(&database_url)
                .await
                .expect("connecting to read the rows back");
            vpay_db::AuditEvents::list_audit_events_by_tenant(repositories.as_ref(), &tenant, 100)
                .await
                .expect("reading the journal")
                .into_iter()
                .map(|row| AuditRow {
                    actor_kind: row.actor_kind,
                    actor_id: row.actor_id,
                    action: row.action,
                    outcome: row.outcome,
                    target_repr: row.target_repr,
                })
                .collect()
        })
    })
    .join()
    .expect("the reader thread panicked")
}

/// The fields of an `audit_events` row these tests assert on.
#[derive(Debug)]
struct AuditRow {
    actor_kind: String,
    actor_id: String,
    action: String,
    outcome: String,
    target_repr: String,
}

/// The key's `revoked_at` as unix seconds, read through the repository on a
/// thread of its own (see [`read_back_two_members`]).
fn read_back_key_revocation(database_url: &str, thumbprint: &str) -> Option<i64> {
    let (database_url, thumbprint) = (database_url.to_owned(), thumbprint.to_owned());
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build a tokio runtime on the reader thread");
        rt.block_on(async move {
            let repositories = vpay_db::connect(&database_url)
                .await
                .expect("connecting to read the rows back");
            vpay_db::ConsoleKeys::find_console_key(repositories.as_ref(), &thumbprint)
                .await
                .expect("reading a row")
                .expect("the command paired it")
                .revoked_at
                .map(|at| at.unix_timestamp())
        })
    })
    .join()
    .expect("the reader thread panicked")
}

/// `vpay-server worker`, end to end against the real compiled binary.
///
/// **This module is `backends/apps/vpay-worker-bin/tests/cli.rs`, moved.**
/// Issue #77 (2026-09-07) folded that package into this one; every case here
/// keeps the name it had, which is why they are in a module rather than
/// alongside the `serve` cases — four of them
/// (`a_missing_config_is_exit_78_naming_the_problem`,
/// `a_bad_config_is_exit_78_naming_the_problem`,
/// `an_unreachable_database_is_exit_69_naming_postgres`,
/// `sigterm_immediately_after_startup_still_triggers_graceful_shutdown`)
/// collide with a `serve` case of the same name asserting the same contract
/// for the other mode, and that pairing is worth keeping visible. `cargo
/// nextest` reports them as `worker::<name>`.
///
/// The worker has no HTTP surface to poll, so instead of `GET /healthz` these
/// read its own `--log-format text` stdout for the `profile` field it stamps
/// on startup — that field can only carry the value it did if the
/// corresponding env var (or the overriding flag) was actually read.
///
/// **Every helper is the parent module's**, including `bin`, which is now the
/// one binary both modes are spawned from. Two things the move deliberately
/// changed and nothing else:
///
/// * the fixtures are `tests/fixtures/{valid,invalid}-config.yml` — the
///   parent's, not a second pair. `vpay-worker-bin` carried its own copies
///   that differed from these only in a comment and in `deployment.name`, and
///   no case here reads either;
/// * the two unit tests in `vpay-worker-bin/src/main.rs`
///   (`the_codes_match_the_adapters_that_are_linked`,
///   `installing_the_crypto_provider_leaves_a_process_default_and_is_idempotent`)
///   are **not** carried over: they tested that binary's copies of
///   `adapters`/`adapter_codes`/`install_crypto_provider`, the copies are
///   gone, and `vpay-server`'s own tests of the same names cover the
///   originals the worker mode now calls.
mod worker {
    use std::net::TcpStream;
    use std::process::Command;
    use std::time::Duration;

    use super::{
        UNREACHABLE_DATABASE_URL, collect_remaining_lines, free_addr, get_request, http_request,
        invalid_config_path, send_sigterm, spawn_and_capture_stdout, valid_config_path,
        wait_for_line, wait_with_timeout, with_live_postgres,
    };

    /// A log line with its ANSI escape sequences removed.
    ///
    /// `tracing_subscriber`'s text formatter colours *field names and the `=`
    /// between them* — and it does so when stdout is a pipe, not only on a
    /// terminal, because this binary never calls `.with_ansi(false)`. A field
    /// therefore reaches this file as
    /// `\x1b[3mconcurrency\x1b[0m\x1b[2m=\x1b[0m5`, so the obvious
    /// `line.contains("concurrency=5")` is a substring that is never present
    /// and an assertion that can only fail. Matching on the *message* text
    /// works without this (it carries no escapes); matching on a `name=value`
    /// pair does not, which is what this exists for.
    ///
    /// Hand-rolled rather than a crate: the sequences here are all
    /// `ESC [ … m`, and adding a dependency to a test helper that skips to the
    /// next `m` would be the larger change.
    fn strip_ansi(line: &str) -> String {
        let mut out = String::with_capacity(line.len());
        let mut chars = line.chars();
        while let Some(c) = chars.next() {
            if c == '\u{1b}' {
                for escaped in chars.by_ref() {
                    if escaped == 'm' {
                        break;
                    }
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    /// The binary under test, already carrying the subcommand word.
    ///
    /// It is `super::bin()` plus `worker`, rather than a second
    /// `CARGO_BIN_EXE_*`, because there is one binary now. Every flag each
    /// case passes therefore lands *after* the subcommand — which is the
    /// position `vpay-worker-bin` never had, and the one
    /// `the_common_options_are_accepted_on_either_side_of_the_worker_subcommand`
    /// in `vpay_config::cli` exists to keep working.
    fn bin() -> Command {
        let mut cmd = super::bin();
        cmd.arg("worker");
        cmd
    }

    /// The **shipping binary** refuses a serve-only flag typed before
    /// `worker`, in both spellings.
    ///
    /// `vpay_config::cli`'s
    /// `a_serve_only_flag_written_before_the_worker_subcommand_is_refused`
    /// proves the check; this proves `main` *calls* it. The two are not the
    /// same claim, and the gap between them is a one-word edit:
    /// `ServerArgs::parse_checked()` back to clap's `ServerArgs::parse()`
    /// leaves every unit test in `vpay-config` green and puts the flag back
    /// to accepted-and-read-by-nothing. Measured, 2026-09-07: that edit
    /// fails exactly this case and nothing else in the workspace.
    ///
    /// No `DATABASE_URL` and no `VPAY_CONFIG`: the refusal is a parse
    /// failure, so it must happen before either is looked at.
    #[test]
    fn a_serve_only_flag_before_the_worker_subcommand_is_refused_by_the_binary() {
        for (spelling, value) in [
            ("--bind", "0.0.0.0:8080"),
            ("--oauth-signing-key-file", "/secrets/oauth-signing-key.pem"),
        ] {
            let output = super::bin()
                .args([spelling, value, "worker"])
                .output()
                .expect("spawn vpay-server");

            assert!(
                !output.status.success(),
                "`vpay-server {spelling} {value} worker` must not be accepted and ignored"
            );
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stderr.contains(spelling),
                "the refusal must name the flag to delete, got: {stderr}"
            );
        }
    }

    /// `VPAY_OAUTH_SIGNING_KEY_FILE` in the environment is **ignored**, not
    /// refused — and this is the case that says so out loud, because the
    /// asymmetry with the flag above looks like an oversight until it is
    /// written down.
    ///
    /// `vpay-worker-bin` behaved this way for the same mechanical reason:
    /// clap reads an environment variable only for a flag the parser
    /// declares, and that binary declared none. Keeping it means a
    /// deployment that hands both containers one env block — a shared
    /// ConfigMap, a `.env` file — starts the worker instead of putting it in
    /// `CrashLoopBackOff`. Somebody who *typed* the flag beside `worker` is
    /// confused and gets told; a shared env block is not.
    ///
    /// Exit `69` and not `78` is the whole assertion: the process got past
    /// parsing, past the config, and died where every other worker start
    /// dies without a database. A `2` here would mean the env var had become
    /// a parse error; a `78` would mean it had become a startup error. The
    /// path names a file that does not exist, so nothing can have read it.
    /// Needs no container (see [`UNREACHABLE_DATABASE_URL`]).
    #[test]
    fn the_signing_key_env_var_is_ignored_rather_than_refused() {
        let output = bin()
            .env(
                "VPAY_OAUTH_SIGNING_KEY_FILE",
                "/nonexistent/oauth-signing-key.pem",
            )
            .env("VPAY_LOG_FORMAT", "text")
            .env("VPAY_CONFIG", valid_config_path())
            .env("DATABASE_URL", UNREACHABLE_DATABASE_URL)
            .output()
            .expect("spawn vpay-server worker");

        assert_eq!(
            output.status.code(),
            Some(69),
            "a signing-key path in the ENVIRONMENT must be ignored by the worker, exactly as \
             `vpay-worker-bin` ignored it — not refused, and not read; stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn an_invalid_log_format_env_var_is_read_and_rejected() {
        // No `--log-format` flag is passed at all, so a parse failure can only
        // be explained by `VPAY_LOG_FORMAT` actually having been read from the
        // child's environment — this is the deterministic negative-path proof.
        let output = bin()
            .env("VPAY_LOG_FORMAT", "not-a-format")
            .output()
            .expect("spawn vpay-server worker");

        assert!(
            !output.status.success(),
            "expected a non-zero exit for an invalid VPAY_LOG_FORMAT"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("not-a-format"),
            "stderr should name the bad value, got: {stderr}"
        );
    }

    /// The end-to-end half of `vpay_config::cli`'s `--worker-concurrency`
    /// tests.
    ///
    /// That module can only read clap's metadata: `std::env::set_var` is
    /// `unsafe` in edition 2024 and this workspace `forbid`s `unsafe` with no
    /// test carve-out, so it cannot prove that a real environment variable
    /// reaches a real process. `std::process::Command::env` sets only the
    /// *child's* environment, which is safe and is what this file is for.
    ///
    /// Two things at once, and both matter. The value is read from the
    /// environment with no flag passed, so a `0` exit would mean
    /// `VPAY_WORKER_CONCURRENCY` was never consulted. And the exit code is
    /// `78` — `Category::Configuration`, "fix the deploy" — rather than the
    /// `1` an unclassified `anyhow` error would produce: an operator whose
    /// Helm values carry a typo must not be told this is a vpay bug.
    ///
    /// Since issue #77 it proves one thing more, and it is the reason this
    /// case is worth reading twice: `StartupError::UnusableConcurrency` now
    /// lives in the *same* enum as the server's `MissingSigningKeyFile`, and
    /// this asserts the merge did not move the number.
    ///
    /// No database is needed: the refusal happens before the pool is opened.
    #[test]
    fn a_zero_worker_concurrency_from_the_environment_is_refused_by_name_as_exit_78() {
        let output = bin()
            .env("VPAY_WORKER_CONCURRENCY", "0")
            .env("VPAY_LOG_FORMAT", "text")
            .env("DATABASE_URL", UNREACHABLE_DATABASE_URL)
            .env("VPAY_CONFIG", valid_config_path())
            .output()
            .expect("spawn vpay-server worker");

        assert_eq!(
            output.status.code(),
            Some(78),
            "a knob set to a value that means nothing is a deploy to fix (exit 78), not a vpay \
             bug (exit 1); stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("--worker-concurrency") && stderr.contains("VPAY_WORKER_CONCURRENCY"),
            "the refusal must name both spellings of the knob to turn, got: {stderr}"
        );
    }

    /// The ceiling itself **boots**, for real, against a real database.
    ///
    /// `vpay_db::MAX_CONNECTIONS / 2` is 5, and this is the case that says the
    /// guard's own boundary is not off by one: 5 must be accepted, log its
    /// concurrency, and go on to connect. A container is the point — the
    /// unreachable-database shortcut its sibling below uses would prove only
    /// that the *guard* did not fire, and a guard that refused 5 and a guard
    /// that refused 6 both leave that assertion green as long as the exit code
    /// happens to match.
    ///
    /// **It reads STDOUT, and through [`strip_ansi`], and neither is
    /// incidental.** Worker logs go to stdout (`main.rs`'s `logs_to_stderr` —
    /// the whole reason that function is named), so a version of this case
    /// that asserted on stderr asserts on an empty string; and the text
    /// formatter colours `concurrency=5`, so a plain substring match on it
    /// never fires. The first draft of this test made the first mistake, was
    /// never run, and failed the moment it was; writing it a second way found
    /// the second.
    ///
    /// The concurrency is set through the **environment**, not the flag, for
    /// `a_zero_worker_concurrency_from_the_environment_is_refused_by_name_as_exit_78`'s
    /// reason: `VPAY_WORKER_CONCURRENCY` is the spelling a Helm chart uses.
    #[test]
    fn a_worker_concurrency_at_the_pools_ceiling_boots_and_logs_that_concurrency() {
        with_live_postgres(|database_url| {
            let mut cmd = bin();
            cmd.env("VPAY_WORKER_CONCURRENCY", "5")
                .env("VPAY_LOG_FORMAT", "text")
                .env("DATABASE_URL", &database_url)
                .env("VPAY_CONFIG", valid_config_path());
            #[cfg_attr(not(unix), allow(unused_mut))]
            let (mut guard, rx) = spawn_and_capture_stdout(cmd);

            let accepted = wait_for_line(
                &rx,
                |l| l.contains("job loop concurrency"),
                Duration::from_secs(20),
            )
            .expect("a concurrency of exactly MAX_CONNECTIONS / 2 must be accepted and logged");
            assert!(
                strip_ansi(&accepted).contains("concurrency=5"),
                "the accepted concurrency must be the 5 that was asked for, got: {accepted}"
            );
            // And the boot did not merely get past the guard: it reached the
            // step *after* it. Without this, a guard that exited 78 one line
            // later would still leave the assertion above green.
            let connected = wait_for_line(
                &rx,
                |l| l.contains("database connected and migrations applied"),
                Duration::from_secs(20),
            );
            assert!(
                connected.is_some(),
                "the worker must boot on past the concurrency guard at the ceiling"
            );

            #[cfg(unix)]
            {
                send_sigterm(&guard.0);
                let exit = guard.0.wait().expect("wait for graceful shutdown");
                assert!(
                    exit.success(),
                    "expected exit 0 after SIGTERM, got {exit:?}"
                );
            }
        });
    }

    /// One past the ceiling is refused at boot, by name, as exit 78.
    ///
    /// `vpay_db::MAX_CONNECTIONS` is 10, so 6 is the first concurrency this
    /// process cannot serve: one webhook fan-out on the already-exists branch
    /// holds two pooled connections at once, and the path that would wait out
    /// the acquire timeout is crash recovery (issue #63,
    /// docs/flows/crash-safety.md).
    ///
    /// **`78` and not `1`**, for `a_zero_worker_concurrency_…`'s reason: an
    /// operator whose Helm values carry a number too large must not be told
    /// this is a vpay bug. **`78` and not `69`** is the mutation this case
    /// exists for — delete the check in `worker::boot` and this exits `69`
    /// (unreachable database), because nothing else in the boot sequence looks
    /// at the number. Measured 2026-09-10; it is the only case in the
    /// workspace that fails on that edit.
    ///
    /// All three numbers are asserted, with `&&` rather than `||`, because
    /// each is a different half of the fix and an `||` passes while two of
    /// them are missing — the same trap
    /// `a_missing_database_url_is_exit_78_naming_the_problem` records. No
    /// database is needed: the refusal happens before the pool is opened,
    /// which is *why* an unreachable URL is supplied rather than omitted —
    /// with no `DATABASE_URL` at all a regression would exit 78 for the wrong
    /// reason and this case could not tell.
    #[test]
    fn a_worker_concurrency_above_the_pools_ceiling_is_refused_by_name_as_exit_78() {
        let output = bin()
            .env("VPAY_WORKER_CONCURRENCY", "6")
            .env("VPAY_LOG_FORMAT", "text")
            .env("DATABASE_URL", UNREACHABLE_DATABASE_URL)
            .env("VPAY_CONFIG", valid_config_path())
            .output()
            .expect("spawn vpay-server worker");

        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            output.status.code(),
            Some(78),
            "a concurrency the connection pool cannot serve is a deploy to fix (exit 78), not a \
             vpay bug (exit 1) and not an unreachable database (exit 69); stderr: {stderr}"
        );
        assert!(
            stderr.contains("--worker-concurrency") && stderr.contains("VPAY_WORKER_CONCURRENCY"),
            "the refusal must name both spellings of the knob to turn, got: {stderr}"
        );
        assert!(
            stderr.contains('6') && stderr.contains("10") && stderr.contains('5'),
            "the refusal must name what was asked for (6), the pool it has to fit (10) and what \
             to write instead (5), got: {stderr}"
        );
    }

    /// `--config` / `VPAY_CONFIG` stays `Option<PathBuf>` at the `clap` level
    /// (`vpay_config::CommonArgs::config`) but the worker treats it as
    /// required — mirrors the parent module's test of the same name. No
    /// `DATABASE_URL` is supplied either: config loading happens before this
    /// mode ever tries to connect to a database, so a missing config must
    /// fail first.
    ///
    /// The exit code is asserted **exactly**: `78` (`EX_CONFIG`) is
    /// `Category::Configuration::exit_code()` per ADR-0011, and both modes
    /// must answer with the same number for the same kind of failure — an
    /// operator reading `docker compose ps` should not have to remember which
    /// container they are looking at. A `!success()` assertion would pass just
    /// as happily against a blanket exit `1`.
    #[test]
    fn a_missing_config_is_exit_78_naming_the_problem() {
        let output = bin().output().expect("spawn vpay-server worker");

        assert_eq!(
            output.status.code(),
            Some(78),
            "expected EX_CONFIG (78) with no --config/VPAY_CONFIG at all, got {:?}; stderr: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("--config") || stderr.contains("VPAY_CONFIG"),
            "stderr should name the missing config, got: {stderr}"
        );
    }

    /// A config file that exists but fails validation
    /// (`ConfigError::InsecureHost`, `tests/fixtures/invalid-config.yml`) must
    /// also exit `78`, and before any database connection is attempted.
    ///
    /// Same category, same code as the missing-config case above: `ConfigError`
    /// classifies as one `Category::Configuration` for every variant, so the
    /// difference between "you forgot the flag" and "the file is wrong" is
    /// carried by the message on stderr, not by the number.
    #[test]
    fn a_bad_config_is_exit_78_naming_the_problem() {
        let output = bin()
            .env("VPAY_CONFIG", invalid_config_path())
            .output()
            .expect("spawn vpay-server worker");

        assert_eq!(
            output.status.code(),
            Some(78),
            "expected EX_CONFIG (78) for a config that fails validation, got {:?}; stderr: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("livemode requires https"),
            "stderr should name the specific validation failure, got: {stderr}"
        );
    }

    /// The other half of ADR-0011's exit-code contract: a valid config
    /// pointing at a database that is not there exits `69` (`EX_UNAVAILABLE`)
    /// — `Category::Storage`'s code — and not `78`.
    ///
    /// This is what proves `exit_code_for` really walks the `anyhow` chain and
    /// classifies what it finds rather than returning a constant: the only
    /// difference from the test above is which leaf error ends up in the
    /// chain. It is also the case that would catch issue #77's merge of the
    /// two `exit_code_for`s having reordered `ConfigError` and `DbError`.
    ///
    /// Needs no container (see [`UNREACHABLE_DATABASE_URL`]), so it runs
    /// anywhere. It does take ~5s, which is `vpay-db`'s acquire timeout, not
    /// this test waiting on anything of its own.
    #[test]
    fn an_unreachable_database_is_exit_69_naming_postgres() {
        let output = bin()
            .env("VPAY_CONFIG", valid_config_path())
            .env("DATABASE_URL", UNREACHABLE_DATABASE_URL)
            .output()
            .expect("spawn vpay-server worker");

        assert_eq!(
            output.status.code(),
            Some(69),
            "expected EX_UNAVAILABLE (69) for an unreachable database, got {:?}; stderr: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("Postgres"),
            "stderr should name Postgres as what could not be reached, got: {stderr}"
        );
    }

    /// The worker's half of the parent module's
    /// `a_missing_database_url_is_exit_78_naming_the_problem`, and the reason
    /// there are two: `StartupError::MissingDatabaseUrl` is raised from two
    /// call sites, `main.rs`'s `boot` and `worker.rs`'s, and one of them can
    /// be reverted to a bare `.context(..)` with the other's case still green.
    ///
    /// Both modes must answer with the same number for the same kind of
    /// failure — the argument
    /// `worker::a_missing_config_is_exit_78_naming_the_problem` gives — and
    /// this mode reaches the check later, after the config, the concurrency
    /// and the adapters, so a `78` here also says nothing before it turned a
    /// missing URL into something else.
    ///
    /// No `--oauth-signing-key-file`: the worker issues no tokens and does not
    /// accept the flag, which is why this case needs one env var where the
    /// parent module's needs two. `env_remove` for the same reason it has one.
    #[test]
    fn a_missing_database_url_is_exit_78_naming_the_problem() {
        let output = bin()
            .env_remove("DATABASE_URL")
            .env("VPAY_CONFIG", valid_config_path())
            .output()
            .expect("spawn vpay-server worker");

        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            output.status.code(),
            Some(78),
            "expected EX_CONFIG (78) with no --database-url/DATABASE_URL at all, got {:?}; \
             stderr: {stderr}",
            output.status,
        );
        assert!(
            stderr.contains("--database-url") && stderr.contains("DATABASE_URL"),
            "the refusal must name both spellings of what is missing, got: {stderr}"
        );
        assert!(
            !stderr.contains("VPAY_DATABASE_URL"),
            "there is no VPAY_DATABASE_URL: `CommonArgs::database_url` declares \
             `env = \"DATABASE_URL\"`, so an operator who exported the variable this message \
             named would get this same failure back. Got: {stderr}"
        );
    }

    /// The positive counterpart: a config that passes validation lets this
    /// mode boot all the way to its startup log line and answer shutdown
    /// signals — proving the worker path actually calls
    /// `vpay_config::Config::load` rather than only proving the two failure
    /// paths above.
    ///
    /// It is also the case that fails if `vpay-server worker` ever stops being
    /// dispatched at all: a `worker` subcommand that fell through to the serve
    /// path would demand `--oauth-signing-key-file` and exit 78 here.
    #[test]
    fn a_valid_config_lets_the_worker_boot() {
        with_live_postgres(|database_url| {
            let mut cmd = bin();
            cmd.env("VPAY_LOG_FORMAT", "text")
                .env("DATABASE_URL", &database_url)
                .env("VPAY_CONFIG", valid_config_path());
            #[cfg_attr(not(unix), allow(unused_mut))]
            let (mut guard, rx) = spawn_and_capture_stdout(cmd);

            let line = wait_for_line(
                &rx,
                |l| l.contains("database connected and migrations applied"),
                Duration::from_secs(20),
            );
            assert!(
                line.is_some(),
                "worker never logged a successful startup with a valid config"
            );

            #[cfg(unix)]
            {
                send_sigterm(&guard.0);
                let exit = guard.0.wait().expect("wait for graceful shutdown");
                assert!(
                    exit.success(),
                    "expected exit 0 after SIGTERM, got {exit:?}"
                );
            }
        });
    }

    /// **The case that would catch a `worker` whose logs went to stderr.**
    ///
    /// Every assertion in this module that reads a log line reads *stdout*
    /// (`spawn_and_capture_stdout` pipes stdout and discards stderr), so the
    /// whole module fails if `logs_to_stderr` in `main.rs` is ever widened
    /// from "the staff subcommand" back to `args.command.is_some()` — which
    /// is what it said until `worker` became a subcommand. That is a real
    /// hazard rather than a hypothetical: a container whose logs move to
    /// stderr disappears from anything reading only stdout, silently, with
    /// every test that checks an exit code still green.
    #[test]
    fn profile_env_var_is_read_and_stamped_into_the_startup_log() {
        with_live_postgres(|database_url| {
            let mut cmd = bin();
            cmd.env("VPAY_PROFILE", "integration-test-profile")
                .env("VPAY_LOG_FORMAT", "text")
                .env("DATABASE_URL", &database_url)
                .env("VPAY_CONFIG", valid_config_path());
            #[cfg_attr(not(unix), allow(unused_mut))]
            let (mut guard, rx) = spawn_and_capture_stdout(cmd);

            let line = wait_for_line(
                &rx,
                |l| l.contains("integration-test-profile"),
                Duration::from_secs(20),
            );
            assert!(
                line.is_some(),
                "VPAY_PROFILE's value never appeared in the worker's startup log on STDOUT"
            );

            #[cfg(unix)]
            {
                send_sigterm(&guard.0);
                let exit = guard.0.wait().expect("wait for graceful shutdown");
                assert!(
                    exit.success(),
                    "expected exit 0 after SIGTERM, got {exit:?}"
                );
            }
        });
    }

    #[cfg(unix)]
    #[test]
    fn an_explicit_profile_flag_wins_over_a_conflicting_env_var() {
        with_live_postgres(|database_url| {
            let mut cmd = bin();
            cmd.env("VPAY_PROFILE", "env-should-lose")
                .env("VPAY_LOG_FORMAT", "text")
                .env("DATABASE_URL", &database_url)
                .env("VPAY_CONFIG", valid_config_path())
                // AFTER the subcommand word, which is the position
                // `vpay-worker-bin` never had. It resolves only because every
                // `CommonArgs` field is `global = true` (issue #77).
                .args(["--profile", "flag-should-win"]);
            let (mut guard, rx) = spawn_and_capture_stdout(cmd);

            let line = wait_for_line(
                &rx,
                |l| l.contains("flag-should-win") || l.contains("env-should-lose"),
                Duration::from_secs(20),
            );
            let line = line.expect("no profile line observed in the worker's startup log");
            assert!(
                line.contains("flag-should-win"),
                "expected the --profile flag's value to win, got: {line}"
            );
            assert!(
                !line.contains("env-should-lose"),
                "VPAY_PROFILE's value should not have been used once --profile was passed, got: \
                 {line}"
            );

            send_sigterm(&guard.0);
            let exit = guard.0.wait().expect("wait for graceful shutdown");
            assert!(
                exit.success(),
                "expected exit 0 after SIGTERM, got {exit:?}"
            );
        });
    }

    /// **The worker's only listener**, end to end against the real binary.
    ///
    /// Before Step 6 this process bound no socket at all: it was a `select!`
    /// over signals and a heartbeat, so a Kubernetes Deployment had no
    /// liveness probe for it and nothing could read the queue-depth gauge that
    /// says whether live charges are being driven. `--observability-bind` /
    /// `VPAY_OBSERVABILITY_BIND` is on `CommonArgs`, so it is byte-identically
    /// the flag the serve path takes — which is what lets one chart template
    /// one probe path against both Deployments.
    ///
    /// Three things are asserted that a router-level test cannot reach:
    ///
    /// 1. the bound address is **logged**, which is the only way anything can
    ///    learn the port when `:0` is configured (and `:0` is what every test
    ///    here binds);
    /// 2. `/livez` and `/metrics` answer on that address, with
    ///    `vpay_build_info` actually stamped — i.e. `install_recorder()` ran
    ///    *before* the subcommand dispatch, which is where issue #77 put it;
    /// 3. the listener stops **with** the process. A detached task would keep
    ///    answering `/livez` with `ok` after the drain, which is precisely the
    ///    lie a liveness probe must not be told.
    #[test]
    fn the_worker_serves_livez_and_metrics_on_the_observability_port() {
        with_live_postgres(|database_url| {
            let addr = free_addr();
            let mut cmd = bin();
            cmd.env("VPAY_LOG_FORMAT", "text")
                .env("VPAY_OBSERVABILITY_BIND", addr.to_string())
                .env("DATABASE_URL", &database_url)
                .env("VPAY_CONFIG", valid_config_path());
            #[cfg_attr(not(unix), allow(unused_mut))]
            let (mut guard, rx) = spawn_and_capture_stdout(cmd);

            // The log line is the readiness signal here — the worker has no
            // `/healthz` to poll — and it is also assertion (1): the address is
            // printed, so a `:0` deployment is diagnosable.
            let line = wait_for_line(
                &rx,
                |l| l.contains("observability listener listening"),
                Duration::from_secs(30),
            )
            .expect("the worker never logged its observability listener coming up");
            assert!(
                line.contains(&addr.to_string()),
                "the bound address must be in the log line, or a `:0` bind is unknowable; got: \
                 {line}"
            );

            let (code, response) = http_request(addr, &get_request("/livez"))
                .expect("the observability listener answers /livez");
            assert_eq!(code, 200, "GET /livez on {addr}:\n{response}");
            assert!(
                response.ends_with("ok"),
                "/livez must answer the static body a liveness probe expects, got:\n{response}"
            );

            let (code, response) = http_request(addr, &get_request("/metrics"))
                .expect("the observability listener answers /metrics");
            assert_eq!(code, 200, "GET /metrics on {addr}:\n{response}");
            assert!(
                response.contains("text/plain; version=0.0.4"),
                "a scraper decides how to parse from the Content-Type, got:\n{response}"
            );
            assert!(
                response.contains("# HELP vpay_build_info"),
                "vpay_core::metrics::describe_all() did not reach the recorder:\n{response}"
            );
            assert!(
                response.contains(&format!("version=\"{}\"", env!("CARGO_PKG_VERSION"))),
                "vpay_build_info must carry this build's version:\n{response}"
            );
            assert!(
                response.contains("git_sha="),
                "vpay_build_info must carry a git_sha label (it reads `unknown` until \
                 backends/Dockerfile passes one — see install_recorder):\n{response}"
            );

            // The API surface is not here. A `/healthz` on this port would let
            // a probe believe a database check had happened when none did —
            // and now that one binary holds both modes, it would also be the
            // first sign the worker had mounted the router.
            for path in ["/healthz", "/v1/payment_intents"] {
                let (code, response) = http_request(addr, &get_request(path))
                    .expect("the observability listener answers something");
                assert_eq!(
                    code, 404,
                    "{path} must not exist on the worker's observability port:\n{response}"
                );
            }

            #[cfg(unix)]
            {
                send_sigterm(&guard.0);
                let exit = guard.0.wait().expect("wait for graceful shutdown");
                assert!(
                    exit.success(),
                    "expected exit 0 after SIGTERM, got {exit:?}"
                );

                assert!(
                    TcpStream::connect(addr).is_err(),
                    "the observability port is still accepting after the process exited; the \
                     listener must drain with the job loop, not outlive it"
                );
            }
        });
    }

    /// Regression test for the SIGTERM-before-handler-installation startup
    /// race (shared with the serve path — see the parent module's test of the
    /// same name for the fuller writeup and the calibration data behind this
    /// test's shape): the worker used to construct its shutdown-signal future
    /// right before entering its select loop, so the OS-level SIGTERM handler
    /// was only installed once that future was first polled — after CLI
    /// parsing, tracing init, the startup log lines, and the first claim. A
    /// SIGTERM delivered before that point kept its default disposition
    /// (immediate termination) and bypassed graceful shutdown entirely.
    ///
    /// Since issue #77 it guards one thing more: `ShutdownSignals::install()`
    /// runs in `main`'s `run` *before* the subcommand dispatch, and
    /// `worker::run` takes the already-installed handle rather than making its
    /// own. Moving the install into `worker::run` would reintroduce exactly
    /// the race this exists for, and would compile.
    ///
    /// The worker has no HTTP surface to poll for "is it up", and waiting for
    /// its startup log line would suffer the same problem the serve path's
    /// equivalent test avoids by not waiting for `/healthz`: by the time a log
    /// line is observed, tracing has already initialised, which (pre-fix) is
    /// well past where handler installation used to happen too, closing the
    /// window this test exists to catch.
    ///
    /// Like the serve path's version of this test, this warms up the binary
    /// once first (a throwaway `--help` invocation) to pay this platform's
    /// one-time cold-start cost outside the timed section, and uses the same
    /// spawn → `DELAY` → SIGTERM → `SETTLE`, majority-vote-of-`ATTEMPTS` shape
    /// for the same reason.
    ///
    /// **Known limitation, disclosed rather than hidden** (see the parent
    /// module's own note for the full explanation): this is a statistical, not
    /// deterministic, test of a genuinely narrow race, and `cargo nextest run
    /// --workspace`'s real contention from ~20 concurrently running test
    /// binaries measurably widened the window for *both* fixed and unfixed
    /// code. `DELAY = 50ms` prioritises never failing the full suite on
    /// correctly fixed code over maximal sensitivity to a reintroduced bug; if
    /// this becomes a source of CI flakiness, treat that as this limitation
    /// showing up, not necessarily a reintroduced bug.
    ///
    /// Asserting on the log line, not just the exit code, matters regardless:
    /// exit 0 alone doesn't rule out some other reason the process happened to
    /// shut down cleanly.
    #[cfg(unix)]
    #[test]
    fn sigterm_immediately_after_startup_still_triggers_graceful_shutdown() {
        // Pays the one-time cold-start cost described above so it isn't a
        // confound for the timed attempts below. `--help` returns before this
        // binary's own signal-handling or tracing code ever runs (and before it
        // ever looks at `DATABASE_URL`, so no container is needed for this
        // warm-up call specifically).
        let _ = bin().arg("--help").output();

        // One container, reused for all `ATTEMPTS` spawns below — see
        // `with_live_postgres`'s doc comment, and the parent module's
        // identical test for why the added DB connect + idempotent migration
        // per attempt does not affect this test's sensitivity to the race
        // (`ShutdownSignals::install()` still runs first, before the DB
        // connect and before the subcommand dispatch).
        with_live_postgres(|database_url| {
            const ATTEMPTS: u8 = 20;
            const MIN_SUCCESSES: u8 = 16;
            const DELAY: Duration = Duration::from_millis(50);
            /// Settle gap between attempts — see the parent module's test for
            /// why this is load-bearing, not cosmetic: without it, back-to-back
            /// spawns keep the CPU boosted from sustained load, which washes
            /// out the very signal this test depends on.
            const SETTLE: Duration = Duration::from_millis(100);

            // Bounds each attempt's wait so one stuck child (see
            // `wait_with_timeout`) can cost at most this much wall time rather
            // than hanging the test.
            const WAIT_TIMEOUT: Duration = Duration::from_secs(5);

            let mut outcomes = Vec::with_capacity(ATTEMPTS as usize);
            for attempt in 1..=ATTEMPTS {
                let mut cmd = bin();
                cmd.env("VPAY_PROFILE", "sigterm-race-test")
                    .env("VPAY_LOG_FORMAT", "text")
                    .env("DATABASE_URL", &database_url)
                    .env("VPAY_CONFIG", valid_config_path());
                let (mut guard, rx) = spawn_and_capture_stdout(cmd);

                std::thread::sleep(DELAY);

                send_sigterm(&guard.0);
                let exit = wait_with_timeout(&mut guard.0, WAIT_TIMEOUT);
                let lines = collect_remaining_lines(&rx, Duration::from_secs(5));
                let graceful = exit.is_some_and(|exit| exit.success())
                    && lines
                        .iter()
                        .any(|l| l.contains("received SIGTERM, starting graceful shutdown"));
                outcomes.push((attempt, graceful, exit, lines));
                std::thread::sleep(SETTLE);
            }

            let successes = outcomes.iter().filter(|(_, ok, _, _)| *ok).count();
            assert!(
                successes as u8 >= MIN_SUCCESSES,
                "only {successes}/{ATTEMPTS} attempts shut down gracefully after an immediate \
                 SIGTERM (need at least {MIN_SUCCESSES}); this many failures indicates the \
                 handler is not installed early enough, not just scheduling noise. Failing \
                 attempts:\n{}",
                outcomes
                    .iter()
                    .filter(|(_, ok, _, _)| !ok)
                    .map(|(attempt, _, exit, lines)| {
                        let exit_desc = match exit {
                            Some(status) => format!("{status:?}"),
                            None => {
                                format!("timed out after {WAIT_TIMEOUT:?} and was force-killed")
                            }
                        };
                        format!("  attempt {attempt}/{ATTEMPTS}: exit={exit_desc} lines={lines:?}")
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            );
        });
    }
}

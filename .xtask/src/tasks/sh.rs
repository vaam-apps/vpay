//! Helpers the ported jobs share: run a child process, look for a tool, wait for an HTTP endpoint.
//!
//! A child never inherits what `cargo run` (the `cargo xtask` alias) or rustup export for xtask's
//! own build: with `RUSTUP_TOOLCHAIN` or `CARGO_MANIFEST_DIR` left in place, a nested `cargo` would
//! build another workspace with this one's toolchain and package metadata.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output, Stdio};
use std::time::{Duration, Instant};

pub type R<T = ()> = Result<T, String>;

/// The variables `cargo run` and rustup set for xtask itself, which a child must not see.
pub fn is_leaked_var(name: &str) -> bool {
    matches!(
        name,
        "RUSTUP_TOOLCHAIN"
            | "CARGO"
            | "CARGO_MANIFEST_DIR"
            | "CARGO_MANIFEST_PATH"
            | "CARGO_BIN_NAME"
            | "CARGO_CRATE_NAME"
            | "CARGO_PRIMARY_PACKAGE"
    ) || name.starts_with("CARGO_PKG_")
        || name.starts_with("CARGO_BIN_EXE_")
}

/// A command line under construction. Nothing runs until `run`, `status`, `output` or `capture`.
#[derive(Clone)]
pub struct Cmd {
    prog: String,
    args: Vec<String>,
    envs: Vec<(String, String)>,
    unset: Vec<String>,
    dir: Option<PathBuf>,
    stdin: Option<Vec<u8>>,
}

impl Cmd {
    pub fn new(prog: &str) -> Self {
        Cmd {
            prog: prog.to_owned(),
            args: Vec::new(),
            envs: Vec::new(),
            unset: Vec::new(),
            dir: None,
            stdin: None,
        }
    }

    pub fn arg(mut self, a: impl AsRef<str>) -> Self {
        self.args.push(a.as_ref().to_owned());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        for a in args {
            self.args.push(a.as_ref().to_owned());
        }
        self
    }

    pub fn env(mut self, k: &str, v: impl AsRef<str>) -> Self {
        self.envs.push((k.to_owned(), v.as_ref().to_owned()));
        self
    }

    pub fn env_remove(mut self, k: &str) -> Self {
        self.unset.push(k.to_owned());
        self
    }

    pub fn dir(mut self, d: impl AsRef<Path>) -> Self {
        self.dir = Some(d.as_ref().to_path_buf());
        self
    }

    pub fn stdin_bytes(mut self, b: &[u8]) -> Self {
        self.stdin = Some(b.to_vec());
        self
    }

    pub fn line(&self) -> String {
        let mut parts = vec![self.prog.clone()];
        parts.extend(self.args.iter().cloned());
        parts.join(" ")
    }

    fn command(&self) -> Command {
        let mut c = Command::new(&self.prog);
        c.args(&self.args);
        for (k, _) in std::env::vars_os() {
            if let Some(k) = k.to_str() {
                if is_leaked_var(k) {
                    c.env_remove(k);
                }
            }
        }
        for k in &self.unset {
            c.env_remove(k);
        }
        for (k, v) in &self.envs {
            c.env(k, v);
        }
        if let Some(d) = &self.dir {
            c.current_dir(d);
        }
        c
    }

    fn spawn_error(&self, e: std::io::Error) -> String {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!("`{}` is not on PATH", self.prog)
        } else {
            format!("running `{}`: {e}", self.line())
        }
    }

    /// Run with the terminal inherited. The exit status, whatever it is.
    pub fn status(&self) -> R<ExitStatus> {
        let mut c = self.command();
        if self.stdin.is_some() {
            c.stdin(Stdio::piped());
        }
        let mut child = c.spawn().map_err(|e| self.spawn_error(e))?;
        if let Some(bytes) = &self.stdin {
            use std::io::Write;
            if let Some(mut si) = child.stdin.take() {
                let _ = si.write_all(bytes);
            }
        }
        child
            .wait()
            .map_err(|e| format!("waiting for `{}`: {e}", self.line()))
    }

    /// Run with the terminal inherited; an error unless it exits 0.
    pub fn run(&self) -> R {
        let st = self.status()?;
        if st.success() {
            Ok(())
        } else {
            Err(format!("`{}` failed ({st})", self.line()))
        }
    }

    /// Run with the terminal inherited; true when it exits 0.
    pub fn ok(&self) -> R<bool> {
        Ok(self.status()?.success())
    }

    /// Run, capture stdout and stderr, and return them whatever the exit status.
    pub fn capture(&self) -> R<Output> {
        let mut c = self.command();
        c.stdout(Stdio::piped()).stderr(Stdio::piped());
        if self.stdin.is_some() {
            c.stdin(Stdio::piped());
        }
        let mut child = c.spawn().map_err(|e| self.spawn_error(e))?;
        if let Some(bytes) = &self.stdin {
            use std::io::Write;
            if let Some(mut si) = child.stdin.take() {
                let _ = si.write_all(bytes);
            }
        }
        child
            .wait_with_output()
            .map_err(|e| format!("waiting for `{}`: {e}", self.line()))
    }

    /// Stdout as text, stderr passed through; an error unless it exits 0.
    pub fn output(&self) -> R<String> {
        let mut c = self.command();
        c.stdout(Stdio::piped()).stderr(Stdio::inherit());
        let out = c.output().map_err(|e| self.spawn_error(e))?;
        if !out.status.success() {
            return Err(format!("`{}` failed ({})", self.line(), out.status));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

pub fn cargo() -> Cmd {
    Cmd::new("cargo")
}

/// True when `tool` is an executable file on PATH.
pub fn which(tool: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|d| {
        let p = d.join(tool);
        is_executable(&p)
    })
}

#[cfg(unix)]
fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(p: &Path) -> bool {
    p.is_file() || p.with_extension("exe").is_file()
}

/// Fail naming the first of `tools` that is missing, in the voice of job `job`.
pub fn need(job: &str, tools: &[&str]) -> R {
    for t in tools {
        if !which(t) {
            return Err(format!("{job}: needs '{t}' on PATH"));
        }
    }
    Ok(())
}

/// Print a `==>` heading.
pub fn step(msg: &str) {
    println!("==> {msg}");
}

pub fn say(msg: &str) {
    println!("{msg}");
}

pub fn warn(msg: &str) {
    eprintln!("{msg}");
}

/// Run this same binary with `args` (a sibling job), terminal inherited.
pub fn run_self(args: &[&str]) -> R {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let st = Command::new(exe)
        .args(args)
        .status()
        .map_err(|e| format!("running `xtask {}`: {e}", args.join(" ")))?;
    if st.success() {
        Ok(())
    } else {
        Err(format!("`xtask {}` failed ({st})", args.join(" ")))
    }
}

/// The HTTP status of a GET (`0` when nothing answered), by `curl`.
pub fn http_code(url: &str, follow: bool, max_time: u32) -> u32 {
    let mut c = Cmd::new("curl").args(["-s", "-o", "/dev/null", "-w", "%{http_code}"]);
    if follow {
        c = c.arg("-L");
    }
    let out = c
        .arg("--max-time")
        .arg(max_time.to_string())
        .arg(url)
        .capture();
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout)
            .trim()
            .parse()
            .unwrap_or(0),
        Err(_) => 0,
    }
}

/// True when a GET of `url` answers a 2xx (`curl -f`) within `max_time` seconds.
pub fn http_ok(url: &str, max_time: u32) -> bool {
    Cmd::new("curl")
        .args(["-fsS", "-o", "/dev/null", "--max-time"])
        .arg(max_time.to_string())
        .arg(url)
        .capture()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Poll `url` once a second until `ready` is true for its status, or `seconds` pass.
pub fn poll_until(seconds: u64, interval: u64, mut probe: impl FnMut(u64) -> bool) -> bool {
    let start = Instant::now();
    let mut i = 0;
    loop {
        i += 1;
        if probe(i) {
            return true;
        }
        if start.elapsed() >= Duration::from_secs(seconds) {
            return false;
        }
        std::thread::sleep(Duration::from_secs(interval));
    }
}

pub fn to_str(p: &Path) -> &str {
    p.to_str().unwrap_or("")
}

pub fn os(s: &OsStr) -> String {
    s.to_string_lossy().into_owned()
}

/// A scratch directory removed when dropped.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new(prefix: &str) -> R<TempDir> {
        let base = std::env::temp_dir();
        let pid = std::process::id();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = base.join(format!("{prefix}-{pid}-{nanos}"));
        std::fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
        Ok(TempDir(dir))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn read(p: &Path) -> R<String> {
    std::fs::read_to_string(p).map_err(|e| format!("read {}: {e}", p.display()))
}

pub fn write(p: &Path, text: &str) -> R {
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    std::fs::write(p, text).map_err(|e| format!("write {}: {e}", p.display()))
}

#[cfg(unix)]
pub fn chmod(p: &Path, mode: u32) -> R {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode))
        .map_err(|e| format!("chmod {}: {e}", p.display()))
}

#[cfg(not(unix))]
pub fn chmod(_p: &Path, _mode: u32) -> R {
    Ok(())
}

/// Write `text` to `p` with mode `mode` from the first byte (no window with a wider mode).
#[cfg(unix)]
pub fn write_private(p: &Path, text: &str, mode: u32) -> R {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let _ = std::fs::remove_file(p);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(p)
        .map_err(|e| format!("create {}: {e}", p.display()))?;
    f.write_all(text.as_bytes())
        .map_err(|e| format!("write {}: {e}", p.display()))?;
    chmod(p, mode)
}

#[cfg(not(unix))]
pub fn write_private(p: &Path, text: &str, _mode: u32) -> R {
    write(p, text)
}

/// `n` random bytes from the operating system.
pub fn random_bytes(n: usize) -> R<Vec<u8>> {
    use std::io::Read;
    let mut buf = vec![0u8; n];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut buf))
        .map_err(|e| format!("read /dev/urandom: {e}"))?;
    Ok(buf)
}

pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// The lines of `text` as a vector (no trailing empty line).
pub fn lines(text: &str) -> Vec<&str> {
    text.lines().collect()
}

/// `grep -F`: true when any line of `text` contains `needle`.
pub fn has(text: &str, needle: &str) -> bool {
    text.contains(needle)
}

/// A line of `text` equal to `exact`.
pub fn has_line(text: &str, exact: &str) -> bool {
    text.lines().any(|l| l == exact)
}

/// Copy directory `from` to `to`, recursively (`cp -R from/. to/`).
pub fn copy_dir(from: &Path, to: &Path) -> R {
    std::fs::create_dir_all(to).map_err(|e| format!("create {}: {e}", to.display()))?;
    let rd = std::fs::read_dir(from).map_err(|e| format!("read {}: {e}", from.display()))?;
    for entry in rd {
        let entry = entry.map_err(|e| format!("read {}: {e}", from.display()))?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        let ty = entry
            .file_type()
            .map_err(|e| format!("stat {}: {e}", src.display()))?;
        if ty.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst)
                .map_err(|e| format!("copy {} to {}: {e}", src.display(), dst.display()))?;
        }
    }
    Ok(())
}

/// Every file under `dir`, recursively, sorted.
pub fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// Remove a file or directory tree; absent is fine.
pub fn rm_rf(p: &Path) {
    if p.is_dir() {
        let _ = std::fs::remove_dir_all(p);
    } else {
        let _ = std::fs::remove_file(p);
    }
}

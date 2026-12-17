//! Jobs that used to be bash scripts: the Tauri plugin's wire types and native compile jobs, the
//! Node SDK's WebAssembly build, and the dashboards generator.

use std::path::{Path, PathBuf};

use super::sh::{Cmd, R, cargo, chmod, copy_dir, jv, read, rm_rf, say, to_str, which, write};

const TAURI_PLUGIN: &str = "sdks/tauri/tauri-plugin-vpay-checkout";

/// `cargo xtask gen-tauri-wire-types`: specta writes the Kotlin, Swift and TypeScript copies of the
/// plugin's wire types, which are never committed.
pub fn wire_types_generate(root: &Path) -> R {
    let plugin = root.join(TAURI_PLUGIN);
    let core = plugin.join("core");
    let targets = [
        ("kotlin", WIRE_KOTLIN),
        ("swift", WIRE_SWIFT),
        ("typescript", WIRE_TS),
    ];
    for (lang, rel) in targets {
        cargo()
            .args([
                "run",
                "--quiet",
                "--example",
                "wire_types",
                "--no-default-features",
                "--features",
                "wire-types",
                "--",
                lang,
            ])
            .arg(to_str(&plugin.join(rel)))
            .dir(&core)
            .run()?;
    }
    Ok(())
}

/// The generated wire-type files of the plugin, relative to the plugin directory.
const WIRE_KOTLIN: &str =
    "android/build/generated/wire-types/kotlin/dev/vpay/tauri/checkout/WireTypes.kt";
const WIRE_SWIFT: &str = "ios/Sources/VpayCheckoutPlugin/Generated/WireTypes.swift";
const WIRE_TS: &str = "guest-js/generated/wire-types.ts";
/// The path the earlier, committed layout used. It must not come back.
const WIRE_LEGACY_KOTLIN: &str =
    "android/src/main/java/dev/vpay/tauri/checkout/generated/WireTypes.kt";

/// `cargo xtask check-tauri-wire-types`: fail when a generated wire-type file is tracked by git or
/// is not ignored by it.
pub fn wire_types_check(root: &Path) -> R {
    let plugin = root.join(TAURI_PLUGIN);
    let tracked = Cmd::new("git")
        .args(["ls-files", "--"])
        .args([
            WIRE_KOTLIN,
            WIRE_SWIFT,
            WIRE_TS,
            WIRE_LEGACY_KOTLIN,
            "guest-js/generated",
            "android/src/main/java/dev/vpay/tauri/checkout/generated",
            "ios/Sources/VpayCheckoutPlugin/Generated",
        ])
        .dir(&plugin)
        .output()?;
    let mut problems = Vec::new();
    if !tracked.trim().is_empty() {
        let list: Vec<String> = tracked.lines().map(|l| format!("  {l}")).collect();
        problems.push(format!(
            "wire types: generated files are tracked by git (they are written at build time):\n{}",
            list.join("\n")
        ));
    }
    for path in [WIRE_KOTLIN, WIRE_SWIFT, WIRE_TS] {
        let ignored = Cmd::new("git")
            .args(["check-ignore", "-q", "--", path])
            .dir(&plugin)
            .capture()?;
        if !ignored.status.success() {
            problems.push(format!("wire types: {path} is not ignored by git"));
        }
    }
    if problems.is_empty() {
        say("check-tauri-wire-types: ok");
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

/// `cargo xtask dashboards`: regenerate every Grafana dashboard under `deploy/dashboards/`.
pub fn dashboards(root: &Path) -> R {
    let dir = root.join("tools/dashboards");
    for script in ["service.py", "rails.py", "platform.py", "readme.py"] {
        Cmd::new("python3").args(["-B", script]).dir(&dir).run()?;
    }
    Ok(())
}

/// `cargo xtask dashboards-check`: regenerate and fail on any difference from what is committed.
pub fn dashboards_check(root: &Path) -> R {
    dashboards(root)?;
    let diff = Cmd::new("git")
        .args(["diff", "--exit-code", "--", "deploy/dashboards"])
        .dir(root)
        .ok()?;
    let status = Cmd::new("git")
        .args(["status", "--porcelain", "--", "deploy/dashboards"])
        .dir(root)
        .output()?;
    if !diff || !status.trim().is_empty() {
        if !status.trim().is_empty() {
            print!("{status}");
        }
        return Err("dashboards-check: deploy/dashboards differs from what tools/dashboards generates: run `cargo xtask dashboards` and commit".into());
    }
    Ok(())
}

/// The version of the `wasm-bindgen` crate that `Cargo.lock` pins.
pub fn wasm_bindgen_pin(lock: &str) -> Option<String> {
    let mut it = lock.lines();
    while let Some(l) = it.next() {
        if l == "name = \"wasm-bindgen\"" {
            let v = it.next()?;
            return Some(v.replace("version = ", "").replace('"', ""));
        }
    }
    None
}

/// Rewrite wasm-bindgen's Node glue so it carries its own bytes. Each of the two lines must be
/// found exactly once, or the glue is not the shape this rewrite expects.
pub fn embed_wasm(glue: &str, b64: &str) -> Result<String, String> {
    let path_line = "const wasmPath = `${__dirname}/vpay_sdk_wasm_bg.wasm`;";
    let bytes_line = "const wasmBytes = require('fs').readFileSync(wasmPath);";
    let (mut path_n, mut bytes_n) = (0, 0);
    let mut out = String::with_capacity(glue.len() + b64.len());
    for l in glue.lines() {
        if l == path_line {
            path_n += 1;
            continue;
        }
        if l == bytes_line {
            bytes_n += 1;
            out.push_str(&format!(
                "const wasmBytes = Buffer.from(\"{b64}\", \"base64\");\n"
            ));
            continue;
        }
        out.push_str(l);
        out.push('\n');
    }
    if path_n != 1 || bytes_n != 1 {
        return Err(
            "wasm-bindgen's glue no longer reads its module the way this job rewrites it".into(),
        );
    }
    Ok(out)
}

/// `cargo xtask build-wasm [--responder]`: the sealing module the Node SDK loads.
pub fn build_wasm(root: &Path, args: &[String]) -> R {
    let responder = args.first().map(String::as_str) == Some("--responder");
    let out = if responder {
        root.join("sdks/nodejs/wasm-test")
    } else {
        root.join("sdks/nodejs/wasm")
    };
    let wanted = wasm_bindgen_pin(&read(&root.join("Cargo.lock"))?)
        .ok_or("build-wasm: no wasm-bindgen entry in Cargo.lock")?;
    if !which("wasm-bindgen") {
        return Err(format!(
            "build-wasm: FAIL — wasm-bindgen is not on PATH.\nbuild-wasm: install the version Cargo.lock pins: cargo install wasm-bindgen-cli --locked --version {wanted}"
        ));
    }
    let found = Cmd::new("wasm-bindgen").arg("--version").output()?;
    let found = found.split_whitespace().nth(1).unwrap_or("").to_owned();
    if found != wanted {
        return Err(format!(
            "build-wasm: FAIL — wasm-bindgen {found} is installed, Cargo.lock pins the crate at {wanted}.\nbuild-wasm: cargo install wasm-bindgen-cli --locked --version {wanted} --force"
        ));
    }
    let _ = Cmd::new("rustup")
        .args(["target", "add", "wasm32-unknown-unknown"])
        .capture();

    // Size over speed: this is a signing call, not a hot loop.
    let mut build = cargo()
        .env("CARGO_PROFILE_RELEASE_OPT_LEVEL", "s")
        .args([
            "build",
            "--release",
            "--locked",
            "--target",
            "wasm32-unknown-unknown",
            "-p",
            "vpay-sdk-wasm",
        ])
        .dir(root);
    if responder {
        build = build.args(["--features", "responder"]);
    }
    build.run()?;

    rm_rf(&out);
    std::fs::create_dir_all(&out).map_err(|e| format!("create {}: {e}", out.display()))?;
    let target = std::env::var("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| root.join("target"));
    let wasm = target.join("wasm32-unknown-unknown/release/vpay_sdk_wasm.wasm");
    Cmd::new("wasm-bindgen")
        .args(["--target", "nodejs", "--out-dir"])
        .arg(to_str(&out))
        .args(["--out-name", "vpay_sdk_wasm"])
        .arg(to_str(&wasm))
        .dir(root)
        .run()?;

    // The glue reads its `.wasm` from `${__dirname}`; a bundler that inlines the glue breaks that
    // path. The module carries its own bytes instead.
    let bytes =
        std::fs::read(out.join("vpay_sdk_wasm_bg.wasm")).map_err(|e| format!("read wasm: {e}"))?;
    let b64 = base64_encode(&bytes);
    let glue_path = out.join("vpay_sdk_wasm.js");
    let embedded =
        embed_wasm(&read(&glue_path)?, &b64).map_err(|e| format!("build-wasm: FAIL — {e}."))?;
    write(&glue_path, &embedded)?;
    // The SDK is ESM; wasm-bindgen emits CommonJS. A nested package.json says which one this is.
    write(&out.join("package.json"), "{ \"type\": \"commonjs\" }\n")?;
    say(&format!("build-wasm: wrote {}", out.display()));
    Ok(())
}

fn base64_encode(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The `tauri` crate's `mobile/<dir>` directory, found through `cargo metadata` of the plugin.
fn tauri_mobile_dir(plugin: &Path, sub: &str) -> Result<PathBuf, String> {
    let manifest = plugin.join("Cargo.toml");
    let out = cargo()
        .args(["metadata", "--format-version", "1", "--manifest-path"])
        .arg(to_str(&manifest))
        .output()?;
    let meta: serde_json::Value =
        serde_json::from_str(&out).map_err(|e| format!("parse cargo metadata: {e}"))?;
    let path = jv(&meta, "packages")
        .as_array()
        .and_then(|ps| ps.iter().find(|p| p["name"] == "tauri"))
        .and_then(|p| p["manifest_path"].as_str())
        .ok_or("no `tauri` package in the plugin's cargo metadata")?;
    Ok(Path::new(path)
        .parent()
        .unwrap_or(Path::new("."))
        .join("mobile")
        .join(sub))
}

/// `cargo xtask compile-tauri-android [gradle args]`: the plugin's Android library with Compose,
/// and its JVM unit tests.
pub fn compile_android(root: &Path, extra: &[String]) -> R {
    let plugin = root.join(TAURI_PLUGIN);
    let here = plugin.join("android-ci");
    let gradle_version = "8.14.3";

    // Gradle 8.14's Kotlin DSL cannot read the version string of the newest JDKs, so a runner's
    // JDK 17 is used when it offers one.
    let mut java_home = None;
    for var in ["JAVA_HOME_17_X64", "JAVA_HOME_17_ARM64"] {
        if let Ok(c) = std::env::var(var)
            && !c.is_empty()
            && Path::new(&c).is_dir()
        {
            java_home = Some(c);
            break;
        }
    }
    let android_home = std::env::var("ANDROID_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::env::var("ANDROID_SDK_ROOT")
                .ok()
                .filter(|s| !s.is_empty())
        })
        .filter(|s| Path::new(s).is_dir())
        .ok_or("compile-tauri-android: ANDROID_HOME is not set to an Android SDK")?;
    write(
        &here.join("local.properties"),
        &format!("sdk.dir={android_home}\n"),
    )?;

    let sdkmanager = Path::new(&android_home).join("cmdline-tools/latest/bin/sdkmanager");
    if !Path::new(&android_home)
        .join("platforms/android-36")
        .is_dir()
    {
        let yes = "y\n".repeat(100);
        let _ = Cmd::new(to_str(&sdkmanager))
            .arg("--licenses")
            .stdin_bytes(yes.as_bytes())
            .capture();
        Cmd::new(to_str(&sdkmanager))
            .arg("platforms;android-36")
            .capture()?;
    }

    let mut path_prefix: Vec<PathBuf> = Vec::new();
    if let Some(j) = &java_home {
        path_prefix.push(Path::new(j).join("bin"));
    }
    let gradle_ok = Cmd::new("gradle")
        .arg("--version")
        .capture()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .any(|l| l.starts_with(&format!("Gradle {gradle_version}")))
        })
        .unwrap_or(false);
    if !gradle_ok {
        let tmp = std::env::var("RUNNER_TEMP").unwrap_or_else(|_| "/tmp".into());
        let dest = Path::new(&tmp).join(format!("gradle-{gradle_version}"));
        if !dest.join("bin/gradle").is_file() {
            let zip = format!("{}.zip", dest.display());
            Cmd::new("curl")
                .args([
                    "-fsSL",
                    &format!(
                        "https://services.gradle.org/distributions/gradle-{gradle_version}-bin.zip"
                    ),
                    "-o",
                    &zip,
                ])
                .run()?;
            Cmd::new("unzip").args(["-q", &zip, "-d", &tmp]).run()?;
        }
        path_prefix.push(dest.join("bin"));
    }

    cargo()
        .args(["fetch", "--manifest-path"])
        .arg(to_str(&plugin.join("Cargo.toml")))
        .run()?;
    let tauri_android = tauri_mobile_dir(&plugin, "android")?;
    if !tauri_android.is_dir() {
        return Err(format!(
            "compile-tauri-android: {} is missing",
            tauri_android.display()
        ));
    }

    // The Kotlin copy of the wire types is not committed: the module's `generateWireTypes` task
    // writes it before Kotlin compiles. Remove any copy first, so a green build proves it did.
    let wire = plugin
        .join("android/build/generated/wire-types/kotlin/dev/vpay/tauri/checkout/WireTypes.kt");
    rm_rf(&wire);

    let mut gradle = Cmd::new("gradle")
        .env("ANDROID_HOME", &android_home)
        .args(["--no-daemon", "--console=plain"])
        .arg(format!("-Ptauri.android.dir={}", tauri_android.display()))
        .args([
            ":tauri-plugin-vpay-checkout:assembleRelease",
            ":tauri-plugin-vpay-checkout:testReleaseUnitTest",
        ])
        .args(extra)
        .dir(&here);
    if let Some(j) = &java_home {
        gradle = gradle.env("JAVA_HOME", j);
    }
    if !path_prefix.is_empty() {
        let old = std::env::var_os("PATH").unwrap_or_default();
        let mut parts = path_prefix.clone();
        parts.extend(std::env::split_paths(&old));
        let joined = std::env::join_paths(parts).map_err(|e| format!("PATH: {e}"))?;
        gradle = gradle.env("PATH", joined.to_string_lossy());
    }
    gradle.run()?;

    if std::fs::metadata(&wire).map(|m| m.len()).unwrap_or(0) == 0 {
        return Err(format!(
            "compile-tauri-android: the build did not generate {}",
            wire.display()
        ));
    }
    say(&format!(
        "compile-tauri-android: generated {}",
        wire.display()
    ));
    Ok(())
}

/// The `NN` of the first `.iOS(.vNN)` in a Swift package manifest.
pub fn ios_minimum(package_swift: &str) -> Option<String> {
    for l in package_swift.lines() {
        if let Some(i) = l.find(".iOS(.v") {
            let digits: String = l[i + 7..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if !digits.is_empty() {
                return Some(digits);
            }
        }
    }
    None
}

/// `cargo xtask compile-tauri-ios`: the plugin's Swift package for the iOS simulator (macOS, Xcode).
pub fn compile_ios(root: &Path) -> R {
    let plugin = root.join(TAURI_PLUGIN);
    let manifest = plugin.join("Cargo.toml");
    // The Swift copy of the wire types is not committed: the crate's build script writes it when it
    // builds for iOS. Remove any copy and run that build script for real.
    let wire = plugin.join("ios/Sources/VpayCheckoutPlugin/Generated/WireTypes.swift");
    rm_rf(&wire);
    Cmd::new("rustup")
        .args(["target", "add", "aarch64-apple-ios"])
        .run()?;
    // swift-rs compiles the package at IPHONEOS_DEPLOYMENT_TARGET; use the package's own minimum.
    let swift = read(&plugin.join("ios/Package.swift"))?;
    let minimum =
        ios_minimum(&swift).ok_or("compile-tauri-ios: no .iOS(.vNN) in ios/Package.swift")?;
    cargo()
        .env("IPHONEOS_DEPLOYMENT_TARGET", format!("{minimum}.0"))
        .args(["check", "--manifest-path"])
        .arg(to_str(&manifest))
        .args(["--target", "aarch64-apple-ios"])
        .run()?;
    if std::fs::metadata(&wire).map(|m| m.len()).unwrap_or(0) == 0 {
        return Err(format!(
            "compile-tauri-ios: build.rs did not generate {}",
            wire.display()
        ));
    }
    say(&format!("compile-tauri-ios: generated {}", wire.display()));

    cargo()
        .args(["fetch", "--manifest-path"])
        .arg(to_str(&manifest))
        .run()?;
    let ios_api = tauri_mobile_dir(&plugin, "ios-api")?;
    if !ios_api.is_dir() {
        return Err(format!(
            "compile-tauri-ios: {} is missing",
            ios_api.display()
        ));
    }
    let dest = plugin.join(".tauri/tauri-api");
    rm_rf(&dest);
    copy_dir(&ios_api, &dest)?;
    make_user_writable(&dest);

    Cmd::new("xcodebuild")
        .args([
            "build",
            "-scheme",
            "tauri-plugin-vpay-checkout",
            "-destination",
            "generic/platform=iOS Simulator",
            "-skipPackagePluginValidation",
            "CODE_SIGNING_ALLOWED=NO",
        ])
        .dir(plugin.join("ios"))
        .run()
}

fn make_user_writable(dir: &Path) {
    for p in super::sh::walk(dir) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(m) = p.metadata() {
                let mode = m.permissions().mode() | 0o200;
                let _ = chmod(&p, mode);
            }
        }
        #[cfg(not(unix))]
        let _ = p;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pin_is_the_line_after_the_crate_name() {
        let lock = "[[package]]\nname = \"wasm-bindgen\"\nversion = \"0.2.99\"\n";
        assert_eq!(wasm_bindgen_pin(lock).as_deref(), Some("0.2.99"));
        assert_eq!(
            wasm_bindgen_pin("name = \"other\"\nversion = \"1\"\n"),
            None
        );
    }

    #[test]
    fn the_glue_is_rewritten_once_or_refused() {
        let glue = "a\nconst wasmPath = `${__dirname}/vpay_sdk_wasm_bg.wasm`;\nconst wasmBytes = require('fs').readFileSync(wasmPath);\nb\n";
        let out = embed_wasm(glue, "QUJD").expect("rewritten");
        assert_eq!(
            out,
            "a\nconst wasmBytes = Buffer.from(\"QUJD\", \"base64\");\nb\n"
        );
        assert!(
            embed_wasm("a\nb\n", "x").is_err(),
            "a glue that has neither line is refused"
        );
        assert!(
            embed_wasm(&format!("{glue}{glue}"), "x").is_err(),
            "two of each is refused"
        );
    }

    #[test]
    fn the_ios_minimum_is_read_from_the_package() {
        assert_eq!(
            ios_minimum("platforms: [.macOS(.v10_13), .iOS(.v15)],").as_deref(),
            Some("15")
        );
        assert_eq!(ios_minimum("platforms: []"), None);
    }
}

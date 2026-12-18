//! The exporter starts in the `FROM scratch` runtime image, which has no OS trust store. It is the incident of
//! 2026-12-03: vpay 0.21.0 exited at start with "the OTLP client could not be built" once a deployment set
//! `OTEL_EXPORTER_OTLP_ENDPOINT` and `OTEL_SERVICE_NAME`, because reqwest 0.13 read the platform's roots and found none.
//!
//! The test runs `start` in a child process (this test binary again) whose `SSL_CERT_FILE` and `SSL_CERT_DIR` name
//! nothing, so the platform has no roots on Linux, and with the variables a deployment sets. Before the fix the
//! child fails on Linux. (macOS reads its keychain whatever the variables say, so there the test only proves the
//! variables start the exporter.)

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::process::Command;

use vpay_telemetry::{Settings, start};

const CHILD: &str = "VPAY_TELEMETRY_TEST_CHILD";

const TEST: &str = "starts_from_the_deployment_variables_with_no_os_trust_store";

/// One test, two roles, so nothing is `#[ignore]`d (an ignored test proves nothing, and `cargo xtask verify-ignored`
/// holds the count at zero). Run normally it starts this binary again with the variables above and asserts the
/// child succeeded; run as that child (`CHILD` set) it starts the exporter.
#[test]
fn starts_from_the_deployment_variables_with_no_os_trust_store() {
    if std::env::var(CHILD).as_deref() == Ok("1") {
        let settings = Settings::from_lookup(|name| std::env::var(name).ok(), "9.9.9", |_| None)
            .expect("the variables are accepted")
            .expect("an endpoint is set, so telemetry is on");
        let guard = start(&settings).expect("starts");
        drop(guard);
        return;
    }
    let exe = std::env::current_exe().unwrap();
    let out = Command::new(exe)
        .args(["--exact", TEST, "--nocapture"])
        .env(CHILD, "1")
        .env("SSL_CERT_FILE", "/nonexistent/ca.pem")
        .env("SSL_CERT_DIR", "/nonexistent")
        .env(
            "OTEL_EXPORTER_OTLP_ENDPOINT",
            "http://ingest-collector-internal.another-telemetry.svc.cluster.local:4318",
        )
        .env("OTEL_SERVICE_NAME", "vpay-server")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "the exporter did not start:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

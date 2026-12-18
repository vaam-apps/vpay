# Dependencies and tests

Verified 2026-11-27 by `cargo tree`: `opentelemetry`, `opentelemetry_sdk` and `opentelemetry-otlp` 0.33.1 (features `http-json`
and `reqwest-blocking-client`: no `tonic`) and `tracing-opentelemetry` 0.34.0, which move together. The HTTP client is the
workspace's `reqwest` 0.13 on rustls with ring, built by this crate and handed to each exporter, so there is one `reqwest`,
no `aws-lc-rs`, no OpenSSL, no `tonic`. `cargo deny check` in CI decides.

## Tests

`cargo test -p vpay-telemetry` covers the settings and refusals; the pipeline against in-memory exporters
(`src/pipeline_tests.rs`: allowlist, parents, 5xx, sampling, a full queue, foreign callsites); the exporter against an
in-process collector (`tests/export.rs`: what arrives, headers, resource, the exporter's own metrics, names and labels
outside the vocabulary not arriving, no byte of a sentinel); a collector that never answers (`tests/hang.rs`); and the
dashboards against the vocabulary (`tests/dashboards.rs`).

Back to the [crate](../README.md).

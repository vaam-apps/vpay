# vpay-telemetry

OpenTelemetry for vpay: **metrics, traces and logs through the OpenTelemetry SDK over OTLP/HTTP with JSON bodies, off
unless an endpoint is set.** [ADR-0039](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0039-opentelemetry-through-the-sdk-and-generated-dashboards.md) says why. The
dashboards that read the export are in [`deploy/dashboards`](../../../deploy/dashboards/README.md).

Only `vpay-server` uses it, in `serve` and `worker`; `staff` and `callbacks` never open a connection to a collector.
Everything else records through the `metrics` and `tracing` facades as before.

CrateStack has no OpenTelemetry exporter (verified 2026-11-27 in the `=0.20.4` sources: `cratestack-service` has a
`tracing_subscriber` formatter only), so this crate uses the SDK, as the owner decided. `/v1` is served by vpay's own router,
whose request span (`vpay_api::make_request_span`) is the one span exported.

- [Configuration](docs/configuration.md) and [what is refused](docs/refused.md)
- [What leaves the process](docs/export.md): [spans](docs/spans.md), [logs and queues](docs/logs.md)
- [Wiring](docs/wiring.md), [layout](docs/layout.md), [dependencies and tests](docs/dependencies.md)

**Not built yet:** spans for the worker's jobs, a span per rail call, a log of every event with its fields (only the
allowlisted ones leave, and almost no event has one), intent-level state counts, and the Helm chart's wiring of the
collector address and headers file.

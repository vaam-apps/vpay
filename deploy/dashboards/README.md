# Dashboards

Three Grafana dashboards for vpay operators. The JSON here is **generated** by the Python scripts in
[`tools/dashboards/`](../../tools/dashboards/) (`cargo xtask dashboards`). Edit the script, never the JSON or these pages: CI
regenerates every file and fails on any difference.

- [`vpay-service.json`](vpay-service.json): [service](service.md), the HTTP API.
- [`vpay-rails.json`](vpay-rails.json): [rails and charges](rails.md), [callbacks and webhooks](webhooks.md).
- [`vpay-platform.json`](vpay-platform.json): [job queue and database](platform.md).

- [Import them into Grafana](import.md).
- [Alert starting points](alerts.md).

They read the metrics the services export over OpenTelemetry
([`vpay-telemetry`](../../backends/crates/vpay-telemetry/README.md)), once a collector has put them in a
Prometheus-compatible store.

**A panel counts what the code recorded, nothing more.** An empty panel means no such event happened, not that it is
healthy. A rail configured against a stub host reports like a live one, and a rail whose adapter is not written reports
`not_implemented`. No panel says a rail works.

# Dashboards

Three Grafana dashboards for vpay operators. The JSON here is **generated** by the Python scripts in
[`tools/dashboards/`](../../tools/dashboards/) (`cargo xtask dashboards`). Edit the script, never the JSON or these pages:
CI regenerates every file and fails on any difference.

- [`vpay-service.json`](vpay-service.json): vpay: service. Panels: [service.md](service.md), [service-2.md](service-2.md).
- [`vpay-rails.json`](vpay-rails.json): vpay: rails, charges and webhooks. Panels: [rails.md](rails.md), [rails-2.md](rails-2.md), [rails-3.md](rails-3.md), [rails-4.md](rails-4.md).
- [`vpay-platform.json`](vpay-platform.json): vpay: job queue and database. Panels: [platform.md](platform.md), [platform-2.md](platform-2.md).

- [Import them into Grafana](import.md).
- [Alert starting points](alerts.md).

They read the metrics the services export over OpenTelemetry
([`vpay-telemetry`](../../backends/crates/vpay-telemetry/README.md)), once a collector has put them in a
Prometheus-compatible store.

**A panel counts what the code recorded, nothing more.** An empty panel means no such event happened, not that it is
healthy. A rail configured against a stub host reports like a live one, and a rail whose adapter is not written reports
`not_implemented`. No panel says a rail works.

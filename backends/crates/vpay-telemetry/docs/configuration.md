# Configuration

The standard `OTEL_*` variables, a strict subset. **No endpoint, no telemetry**: nothing is built, no thread started, no
connection opened, and the series `vpay_telemetry_*` do not exist. A signal is on when it has a URL and is not `none`.

- `OTEL_EXPORTER_OTLP_ENDPOINT`: the collector's base URL; `/v1/traces`, `/v1/metrics`, `/v1/logs` are appended. `OTEL_EXPORTER_OTLP_{TRACES,METRICS,LOGS}_ENDPOINT` give a full URL for one signal.
- `VPAY_OTEL_HEADERS_FILE`: a file of `Name: value` lines sent with every export. https, or this machine only.
- `OTEL_SERVICE_NAME` (default `vpay`), `OTEL_RESOURCE_ATTRIBUTES`: `deployment.environment.name` (or `deployment.environment`) and `service.instance.id` are read, other keys ignored. `service.version` is the release.
- `OTEL_TRACES_SAMPLER`, `OTEL_TRACES_SAMPLER_ARG`: the share of traces kept, 0 to 1 (default 1), decided from the trace id at the root. `always_on`, `always_off`, `traceidratio` and the `parentbased_` forms.
- `OTEL_METRIC_EXPORT_INTERVAL`, `OTEL_BSP_SCHEDULE_DELAY`, `OTEL_EXPORTER_OTLP_TIMEOUT`: milliseconds, 15000, 5000 and 10000 by default.
- `OTEL_TRACES_EXPORTER`, `OTEL_METRICS_EXPORTER`, `OTEL_LOGS_EXPORTER`: `otlp` or `none`.
- `OTEL_SDK_DISABLED`: `true` turns everything off.
- `OTEL_EXPORTER_OTLP_CERTIFICATE`: a PEM CA bundle, the only trust for `https`.

**`service.instance.id`** is the attribute's value, else `HOSTNAME` (a pod's name), else a UUID made at start (new at every restart). Replicas never share one.

Continued: [refused at start](refused.md). Back to the [crate](../README.md).

# Refused at start

The message names the variable, never its value:

- every specification variable the SDK would obey and this exporter does not set itself (`settings::UNSUPPORTED`): per-signal `*_HEADERS`, `*_TIMEOUT`, `*_COMPRESSION`, `*_CERTIFICATE`, `OTEL_EXPORTER_OTLP_METRICS_TEMPORALITY_PREFERENCE`, `OTEL_SPAN_EVENT_COUNT_LIMIT`, `OTEL_SPAN_LINK_COUNT_LIMIT`, the client key and certificate, `OTEL_BLRP_*` and the other `OTEL_BSP_*`, the attribute limits, `OTEL_PROPAGATORS`;
- a protocol other than `http/json`;
- `OTEL_EXPORTER_OTLP_HEADERS`: a credential in an environment variable shows in a process listing, so use the file;
- an endpoint with a user, a password or a query;
- headers over plain `http` to another host.

The SDK reads some `OTEL_*` variables itself when a builder option is unset, so `export.rs` sets each option it has
explicitly (temporality is `Cumulative`) and the rest are refused.
`settings::tests::what_is_not_honoured_is_refused_and_what_is_honoured_is_read` holds the list.

Back to the [crate](../README.md).

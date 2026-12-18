# What leaves the process: spans

**Spans.** One server span per HTTP request: `http.request.method`, `http.route`, `http.response.status_code`,
`vpay.auth.method`, error status on 5xx. `tracing-opentelemetry` records every field, so **each finished span is cleaned at
the exporter** (`filter::clean`):

- Only the fields of `filter::FIELDS` survive, whatever their value. The request span's `path`, `request_id` and raw `method` never do.
- Span events, links and the status message never leave.
- A text value is held to a plain alphabet and 64 bytes (`filter::plain`, else `redacted`). So is the span name.
- An inbound `traceparent` is **not** read: a caller does not choose its request's trace.
- Only spans and events whose target starts with `vpay`, at `INFO` or above, are looked at, by a per-layer filter, so sqlx, hyper and rustls `TRACE` callsites are never dispatched (`foreign_and_verbose_callsites_are_never_dispatched_*`).

Back to the [crate](../README.md).

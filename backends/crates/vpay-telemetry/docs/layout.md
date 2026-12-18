# Layout, dependencies and tests

- `src/settings.rs`: `Settings::from_lookup`, the variables, their refusals, the resource.
- `src/filter.rs`: the allowlist (`FIELDS`, `clean`), the text rules, and wrappers around the SDK's processors and exporters that count, bound and clean.
- `src/layer.rs`: `LogLayer`.
- `src/meter.rs`: `Bridge` (the `metrics` facade into the SDK's instruments) and `Fanout` (the recorder).
- `src/export.rs`: `start` and `Guard::{layer, recorder, shutdown}`: the tracer, meter and logger providers over one `reqwest` client.
- `src/testkit.rs`: feature `testkit`, an in-process collector (`TestCollector`), in no image.

Continued: [dependencies and tests](dependencies.md). Back to the [crate](../README.md).

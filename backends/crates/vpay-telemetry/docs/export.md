# What leaves the process

**Metrics.** `meter::Fanout` is the process's recorder: the Prometheus exporter first (`/metrics` unchanged, still
complete), then `meter::Bridge`. The bridge forwards a series only if its **name is in `vpay_core::metrics::ALL`** (21
names) and only the **label keys in `vpay_core::metrics::LABELS`**. The test `every_documented_label_is_in_the_label_list`
holds `LABELS` to the documented labels, so a label cannot leak to the collector by being added to the listener. Label
values are closed sets (a route pattern, a rail code, a state word, an error code), never an id, amount, phone number or
secret. At most 4096 series are forwarded; the rest are dropped and counted (`vpay_telemetry_dropped_total{signal="metrics"}`).

See [spans](spans.md) and [logs and queues](logs.md). Back to the [crate](../README.md).

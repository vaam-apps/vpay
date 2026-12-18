# What leaves the process: logs and queues

**Logs.** An `INFO`-or-above event of a `vpay*` target is exported only if its message is words of letters only
(`filter::plain_message`: `drain failed (unavailable).` passes; a digit or over 128 bytes becomes `redacted`), with only
allowlisted fields and no `Debug` value. Most vpay log lines carry ids, so most are `redacted` today: the log signal is
honest and nearly empty until messages are written for it.

**Recording never blocks.** Spans and logs wait in a bounded queue (4096, batch 512); a full one drops and counts
(`vpay_telemetry_dropped_total{signal}`). A failed export is retried by the exporter, then dropped and counted
(`vpay_telemetry_exports_total{signal,result}`). `Guard::shutdown(deadline)` flushes on its own thread, so a collector that
never answers costs the deadline and no more (`tests/hang.rs`).

Back to the [crate](../README.md).

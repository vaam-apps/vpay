# vpay: job queue and database (2 of 2)

- `Busiest pool in use`: The largest share of any process's pool checked out right now. Orange at 70%, red at 90%: raise the maximum or add a replica before callers queue. The server's own load (locks, replication, disk) is PostgreSQL's exporter, not this service's.
- `Storage errors in the range`: Classified errors of category Storage (PostgreSQL unreachable, a query failed, a migration broke). Orange at one.
- `Telemetry exports by signal and result`: Export requests per second to the collector, by signal and result. failed is a collector that refuses or does not answer after retries: look at its address, its credential header and the network policy. This series does not exist when telemetry is off.
- `Telemetry dropped by signal`: Spans, logs and metric series the exporter dropped (a full bounded queue, or the cap on distinct series). The exporter never blocks a request: it drops. A band here says the other panels are incomplete.
- `What is not here`: PostgreSQL's own metrics (replication lag, locks, disk, cache hit ratio) come from the database's exporter or its operator, not from this service. The pool panels show the service's view: the connections it holds.

Back to the [dashboards](README.md).

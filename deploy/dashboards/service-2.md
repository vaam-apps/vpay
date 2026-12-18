# vpay: service (2 of 2)

- `Running builds`: How many processes report each version and git sha. More than one row during a rollout is expected; a row that stays after it is a pod that did not restart.
- `Reading this dashboard`: These panels come from the metrics the service exports over OpenTelemetry. A metric exists only for what the code has recorded: **a panel that is empty means no such request has happened, not that it is healthy.** Which parts of vpay run against a real rail and which against a stub is in `docs/status.md`, not here.

Back to the [dashboards](README.md).

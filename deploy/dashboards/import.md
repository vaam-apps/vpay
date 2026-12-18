# Import the dashboards

Needs Grafana 10 or later. In Grafana: *Dashboards, New, Import*, upload each file, pick the Prometheus data source.

From a shell, with a service account token in `GRAFANA_TOKEN` (never in a file of this repository):

```sh
for f in deploy/dashboards/*.json; do
  curl -sS -X POST "$GRAFANA_URL/api/dashboards/db" \
    -H "Authorization: Bearer $GRAFANA_TOKEN" -H 'Content-Type: application/json' \
    -d "{\"dashboard\": $(cat "$f"), \"overwrite\": true}"
done
```

Every dashboard has a **Data source** variable and a **Service** variable (the `job` label, set from `service.name`;
`vpay` unless `OTEL_SERVICE_NAME` says otherwise).

A collector turns the histogram `vpay_http_request_duration_seconds` into `_bucket`, `_count` and `_sum`.

**Unverified:**

- That the deployment's collector and store apply this naming. A store with another scheme needs the queries adjusted.
- That Grafana imports these files on the version a deployment runs. They use only `timeseries`, `stat` and `text` panels.

Back to the [dashboards](README.md).

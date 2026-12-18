# Postgres

There is none in this chart, deliberately. `DATABASE_URL` comes from `database.existingSecret` and nowhere else.

CloudNativePG is the documented in-cluster alternative and is not templated here. Install the operator and a `Cluster`
separately, then point `database.existingSecret` at the Secret CNPG generates (`<cluster>-app`, key `uri`):

```yaml
database:
  existingSecret: vpay-pg-app
  existingSecretKey: uri
networkPolicy:
  database:
    namespace: vpay
    podSelector:
      cnpg.io/cluster: vpay-pg
```

Why not in the chart: backup, PITR and the restore drill are the obligations ADR-0013 records, and a chart that templates a
database implies it owns them. A managed provider owns them, and CNPG's `barmanObjectStore` belongs with whoever operates
the cluster, not in an `if .Values.postgresql.enabled` in a payment gateway's chart.

Back to the [chart](../README.md).

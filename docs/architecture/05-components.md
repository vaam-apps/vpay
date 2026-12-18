# 5. Components of the server

- `vpay-core`: domain types shared by every part.
- `vpay-config`: loads and validates the YAML configuration, then reconciles it into the database.
- `vpay-api`: the Stripe-shaped HTTP surface.
- `vpay-wire`: what a signed `/v1` request binds and what the server accepts.
- `vpay-provider`: the provider port, the one interface every rail implements.
- `vpay-adapter-mtn-momo`, `vpay-adapter-orange-money`, `vpay-adapter-notchpay`: one adapter per rail.
- `vpay-notchpay`: a typed client for the Notch Pay REST API.
- `vpay-worker`: submit, poll, reconcile, deliver.
- `vpay-ledger`: double-entry ledger primitives.
- `vpay-db`: the repository traits every consumer uses, and their PostgreSQL implementations.
- `vpay-telemetry`: traces, metrics and logs through the OpenTelemetry SDK, off unless an endpoint is set.
- `vpay-testkit`: test-only helpers (containers, rail stubs), never linked into the server.

Back to the [building blocks](05-building-block-view.md).
